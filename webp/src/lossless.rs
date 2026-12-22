// Copyright 2026 The image-webp-rattle Authors
// SPDX-License-Identifier: GPL-3.0-only
//! The VP8L bitstream: header, transforms, color cache, Huffman codes and the entropy-coded pixels, decoded in the
//! order of `image-webp` 0.2.5 and with its checks.

use crate::bits::BitReader;
use crate::huffman::HuffmanTree;
use crate::DecodingError;

const GREEN: usize = 0;
const RED: usize = 1;
const BLUE: usize = 2;
const ALPHA: usize = 3;
const DIST: usize = 4;

const ALPHABET_SIZE: [u16; 5] = [256 + 24, 256, 256, 256, 40];

const CODE_LENGTH_CODE_ORDER: [usize; 19] = [17, 18, 0, 1, 2, 3, 4, 5, 16, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];

/// The specification's table of distance codes 1 to 120: the horizontal offset plus 8, and the vertical offset.
const DISTANCE_MAP: [(u8, u8); 120] = [
    (8, 1), (9, 0), (9, 1), (7, 1), (8, 2), (10, 0), (9, 2), (7, 2),
    (10, 1), (6, 1), (10, 2), (6, 2), (8, 3), (11, 0), (9, 3), (7, 3),
    (11, 1), (5, 1), (10, 3), (6, 3), (11, 2), (5, 2), (8, 4), (12, 0),
    (9, 4), (7, 4), (12, 1), (4, 1), (11, 3), (5, 3), (10, 4), (6, 4),
    (12, 2), (4, 2), (8, 5), (11, 4), (5, 4), (12, 3), (4, 3), (13, 0),
    (9, 5), (7, 5), (13, 1), (3, 1), (10, 5), (6, 5), (13, 2), (3, 2),
    (12, 4), (4, 4), (11, 5), (5, 5), (13, 3), (3, 3), (8, 6), (14, 0),
    (9, 6), (7, 6), (14, 1), (2, 1), (10, 6), (6, 6), (14, 2), (2, 2),
    (12, 5), (4, 5), (13, 4), (3, 4), (11, 6), (5, 6), (14, 3), (2, 3),
    (8, 7), (15, 0), (9, 7), (7, 7), (13, 5), (3, 5), (15, 1), (1, 1),
    (12, 6), (4, 6), (14, 4), (2, 4), (10, 7), (6, 7), (15, 2), (1, 2),
    (11, 7), (5, 7), (15, 3), (1, 3), (13, 6), (3, 6), (14, 5), (2, 5),
    (16, 0), (12, 7), (4, 7), (15, 4), (1, 4), (16, 1), (16, 2), (14, 6),
    (2, 6), (16, 3), (13, 7), (3, 7), (15, 5), (1, 5), (16, 4), (14, 7),
    (2, 7), (15, 6), (1, 6), (16, 5), (15, 7), (1, 7), (16, 6), (16, 7),
];

enum Transform {
    Predictor { bits: u8, data: Vec<u8> },
    Color { bits: u8, data: Vec<u8> },
    SubtractGreen,
    ColorIndexing { data: Vec<u8> },
}

struct ColorCache {
    bits: u8,
    colors: Vec<[u8; 4]>,
}

impl ColorCache {
    fn insert(&mut self, c: [u8; 4]) {
        let i = webp_codes::cache_index(c[0], c[1], c[2], c[3], self.bits);
        self.colors[i] = c;
    }
}

struct HuffmanInfo {
    xsize: u16,
    cache: Option<ColorCache>,
    image: Vec<u16>,
    bits: u8,
    mask: u16,
    groups: Vec<Vec<HuffmanTree>>,
}

impl HuffmanInfo {
    fn index(&self, x: u16, y: u16) -> usize {
        if self.bits == 0 {
            return 0;
        }
        let at = (y >> self.bits) as usize * self.xsize as usize + (x >> self.bits) as usize;
        self.image[at] as usize
    }
}

fn subsample(n: u16, bits: u8) -> Result<u16, DecodingError> {
    webp_codes::subsample(n, bits).ok_or(DecodingError::BitStreamError)
}

pub(crate) struct LosslessDecoder<'a> {
    br: BitReader<'a>,
    transforms: [Option<Transform>; 4],
    order: Vec<u8>,
    width: u16,
    height: u16,
}

impl<'a> LosslessDecoder<'a> {
    pub(crate) fn new(data: &'a [u8]) -> LosslessDecoder<'a> {
        LosslessDecoder { br: BitReader::new(data), transforms: [None, None, None, None], order: Vec::new(), width: 0, height: 0 }
    }

    /// Decodes the image into `buf`, four bytes a pixel in the order red, green, blue, alpha.
    pub(crate) fn decode_frame(&mut self, width: u32, height: u32, buf: &mut [u8]) -> Result<(), DecodingError> {
        self.decode_frame_with(width, height, false, buf)
    }

    /// As `decode_frame`; with `implicit` the stream has no header, as in an ALPH chunk, and the sizes are given.
    pub(crate) fn decode_frame_with(&mut self, width: u32, height: u32, implicit: bool, buf: &mut [u8]) -> Result<(), DecodingError> {
        if implicit {
            self.width = width as u16;
            self.height = height as u16;
        } else {
            self.read_header(width, height)?;
        }
        self.decode_body(buf)
    }

    fn read_header(&mut self, width: u32, height: u32) -> Result<(), DecodingError> {
        let signature = self.br.read_bits(8)?;
        if signature != 0x2f {
            return Err(DecodingError::LosslessSignatureInvalid(signature as u8));
        }
        self.width = self.br.read_bits(14)? as u16 + 1;
        self.height = self.br.read_bits(14)? as u16 + 1;
        if self.width as u32 != width || self.height as u32 != height {
            return Err(DecodingError::InconsistentImageSizes);
        }
        let _alpha = self.br.read_bits(1)?;
        let version = self.br.read_bits(3)?;
        if version != 0 {
            return Err(DecodingError::VersionNumberInvalid(version as u8));
        }
        Ok(())
    }

    fn decode_body(&mut self, buf: &mut [u8]) -> Result<(), DecodingError> {
        let xsize = self.read_transforms()?;
        let size = xsize as usize * self.height as usize * 4;
        if buf.len() < size {
            return Err(DecodingError::ImageTooLarge);
        }
        let mut image = vec![0u8; size];
        self.decode_image_stream(xsize, self.height, true, &mut image)?;
        let mut width = xsize;
        let mut k = self.order.len();
        while k > 0 {
            k -= 1;
            let t = self.order[k] as usize;
            let next = match &self.transforms[t] {
                Some(Transform::Predictor { bits, data }) => {
                    webp_transform::unpredict(&image, width as usize, *bits, data)
                }
                Some(Transform::Color { bits, data }) => webp_transform::uncolor(&image, width as usize, *bits, data),
                Some(Transform::SubtractGreen) => webp_transform::ungreen(&image),
                Some(Transform::ColorIndexing { data }) => {
                    width = self.width;
                    webp_transform::unindex(&image, width as usize, self.height as usize, data)
                }
                None => None,
            };
            image = next.ok_or(DecodingError::TransformError)?;
        }
        let n = width as usize * self.height as usize * 4;
        if image.len() < n || buf.len() < n {
            return Err(DecodingError::ImageTooLarge);
        }
        buf[..n].copy_from_slice(&image[..n]);
        Ok(())
    }

    fn read_transforms(&mut self) -> Result<u16, DecodingError> {
        let mut xsize = self.width;
        while self.br.read_bits(1)? == 1 {
            let kind = self.br.read_bits(2)? as usize;
            if self.transforms[kind].is_some() {
                return Err(DecodingError::TransformError);
            }
            self.order.push(kind as u8);
            let t = if kind == 0 || kind == 1 {
                let bits = self.br.read_bits(3)? as u8 + 2;
                let bx = subsample(xsize, bits)?;
                let by = subsample(self.height, bits)?;
                let mut data = vec![0u8; bx as usize * by as usize * 4];
                self.decode_image_stream(bx, by, false, &mut data)?;
                if kind == 0 {
                    Transform::Predictor { bits, data }
                } else {
                    Transform::Color { bits, data }
                }
            } else if kind == 2 {
                Transform::SubtractGreen
            } else {
                let size = self.br.read_bits(8)? as u16 + 1;
                let mut map = vec![0u8; size as usize * 4];
                self.decode_image_stream(size, 1, false, &mut map)?;
                let bits = webp_transform::pack_bits(size as usize);
                xsize = subsample(xsize, bits)?;
                Transform::ColorIndexing { data: webp_transform::sum_table(&map) }
            };
            self.transforms[kind] = Some(t);
        }
        Ok(xsize)
    }

    fn decode_image_stream(&mut self, xsize: u16, ysize: u16, is_argb: bool, data: &mut [u8]) -> Result<(), DecodingError> {
        let cache_bits = self.read_color_cache()?;
        let cache = match cache_bits {
            Some(bits) => Some(ColorCache { bits, colors: vec![[0u8; 4]; 1usize << bits] }),
            None => None,
        };
        let info = self.read_huffman_codes(is_argb, xsize, ysize, cache)?;
        self.decode_image_data(xsize, ysize, info, data)
    }

    fn read_color_cache(&mut self) -> Result<Option<u8>, DecodingError> {
        if self.br.read_bits(1)? == 1 {
            let bits = self.br.read_bits(4)? as u8;
            if bits < 1 || bits > 11 {
                return Err(DecodingError::InvalidColorCacheBits(bits));
            }
            Ok(Some(bits))
        } else {
            Ok(None)
        }
    }

    fn read_huffman_codes(&mut self, read_meta: bool, xsize: u16, ysize: u16, cache: Option<ColorCache>) -> Result<HuffmanInfo, DecodingError> {
        let mut num_groups = 1u32;
        let mut bits = 0u8;
        let mut hx = 1u16;
        let mut image = Vec::new();
        if read_meta && self.br.read_bits(1)? == 1 {
            bits = self.br.read_bits(3)? as u8 + 2;
            hx = subsample(xsize, bits)?;
            let hy = subsample(ysize, bits)?;
            let mut data = vec![0u8; hx as usize * hy as usize * 4];
            self.decode_image_stream(hx, hy, false, &mut data)?;
            let mut p = 0;
            while p + 4 <= data.len() {
                let code = ((data[p] as u16) << 8) | data[p + 1] as u16;
                if code as u32 >= num_groups {
                    num_groups = code as u32 + 1;
                }
                image.push(code);
                p += 4;
            }
        }
        let mut groups = Vec::new();
        let mut g = 0;
        while g < num_groups {
            let mut group = Vec::new();
            let mut j = 0;
            while j < 5 {
                let mut size = ALPHABET_SIZE[j];
                if j == 0 {
                    if let Some(c) = &cache {
                        size += 1 << c.bits;
                    }
                }
                group.push(self.read_huffman_code(size)?);
                j += 1;
            }
            groups.push(group);
            g += 1;
        }
        let mask = if bits == 0 { 0xffff } else { (1u16 << bits) - 1 };
        Ok(HuffmanInfo { xsize: hx, cache, image, bits, mask, groups })
    }

    fn read_huffman_code(&mut self, alphabet: u16) -> Result<HuffmanTree, DecodingError> {
        let simple = self.br.read_bits(1)? == 1;
        if simple {
            let num = self.br.read_bits(1)? + 1;
            let first_8 = self.br.read_bits(1)? as u8;
            let zero = self.br.read_bits(1 + 7 * first_8)? as u16;
            if zero >= alphabet {
                return Err(DecodingError::BitStreamError);
            }
            if num == 1 {
                Ok(HuffmanTree::single(zero))
            } else {
                let one = self.br.read_bits(8)? as u16;
                if one >= alphabet {
                    return Err(DecodingError::BitStreamError);
                }
                Ok(HuffmanTree::two(zero, one))
            }
        } else {
            let mut cl = vec![0u16; 19];
            let count = 4 + self.br.read_bits(4)? as usize;
            let mut i = 0;
            while i < count {
                cl[CODE_LENGTH_CODE_ORDER[i]] = self.br.read_bits(3)? as u16;
                i += 1;
            }
            let lengths = self.read_code_lengths(&cl, alphabet)?;
            HuffmanTree::build(&lengths)
        }
    }

    fn read_code_lengths(&mut self, cl: &[u16], num_symbols: u16) -> Result<Vec<u16>, DecodingError> {
        let table = HuffmanTree::build(cl)?;
        let mut max_symbol = if self.br.read_bits(1)? == 1 {
            let nbits = 2 + 2 * self.br.read_bits(3)? as u8;
            let max_minus_two = self.br.read_bits(nbits)? as u16;
            if max_minus_two > num_symbols - 2 {
                return Err(DecodingError::BitStreamError);
            }
            2 + max_minus_two
        } else {
            num_symbols
        };
        let mut lengths = vec![0u16; num_symbols as usize];
        let mut prev = 8u16;
        let mut symbol = 0u16;
        while symbol < num_symbols {
            if max_symbol == 0 {
                break;
            }
            max_symbol -= 1;
            self.br.fill();
            let len = table.read_symbol(&mut self.br)?;
            if len < 16 {
                lengths[symbol as usize] = len;
                symbol += 1;
                if len != 0 {
                    prev = len;
                }
            } else {
                let slot = len - 16;
                let (extra, offset) = if slot == 0 {
                    (2, 3)
                } else if slot == 1 {
                    (3, 3)
                } else if slot == 2 {
                    (7, 11)
                } else {
                    return Err(DecodingError::BitStreamError);
                };
                let mut repeat = self.br.read_bits(extra)? as u16 + offset;
                if symbol + repeat > num_symbols {
                    return Err(DecodingError::BitStreamError);
                }
                let value = if slot == 0 { prev } else { 0 };
                while repeat > 0 {
                    repeat -= 1;
                    lengths[symbol as usize] = value;
                    symbol += 1;
                }
            }
        }
        Ok(lengths)
    }

    /// A length or a distance: its prefix code, then its extra bits.
    fn copy_value(&mut self, code: u16) -> Result<usize, DecodingError> {
        let extra = webp_codes::prefix_extra(code).ok_or(DecodingError::BitStreamError)?;
        let bits = self.br.peek(extra) as u32;
        if extra > 0 {
            self.br.consume(extra)?;
        }
        let v = webp_codes::prefix_value(code, bits).ok_or(DecodingError::BitStreamError)?;
        Ok(v as usize)
    }

    fn decode_image_data(&mut self, width: u16, height: u16, mut info: HuffmanInfo, data: &mut [u8]) -> Result<(), DecodingError> {
        let num_values = width as usize * height as usize;
        let mut group = info.index(0, 0);
        let mut index = 0usize;
        let mut next_block_start = 0usize;
        while index < num_values {
            self.br.fill();
            if index >= next_block_start {
                let x = index % width as usize;
                let y = index / width as usize;
                let end = x | info.mask as usize;
                next_block_start = if end < width as usize - 1 { end } else { width as usize - 1 } + y * width as usize + 1;
                group = info.index(x as u16, y as u16);
                let tree = &info.groups[group];
                if tree[GREEN].is_single() && tree[RED].is_single() && tree[BLUE].is_single() && tree[ALPHA].is_single() {
                    let code = tree[GREEN].read_symbol(&mut self.br)?;
                    if code < 256 {
                        let n = if info.bits == 0 { num_values } else { next_block_start - index };
                        let red = tree[RED].read_symbol(&mut self.br)?;
                        let blue = tree[BLUE].read_symbol(&mut self.br)?;
                        let alpha = tree[ALPHA].read_symbol(&mut self.br)?;
                        let value = [red as u8, code as u8, blue as u8, alpha as u8];
                        let mut i = 0;
                        while i < n {
                            let at = (index + i) * 4;
                            data[at..at + 4].copy_from_slice(&value);
                            i += 1;
                        }
                        if let Some(c) = info.cache.as_mut() {
                            c.insert(value);
                        }
                        index += n;
                        continue;
                    }
                }
            }
            let tree = &info.groups[group];
            let code = tree[GREEN].read_symbol(&mut self.br)?;
            if code < 256 {
                let red = tree[RED].read_symbol(&mut self.br)? as u8;
                let blue = tree[BLUE].read_symbol(&mut self.br)? as u8;
                if self.br.nbits < 15 {
                    self.br.fill();
                }
                let alpha = tree[ALPHA].read_symbol(&mut self.br)? as u8;
                let at = index * 4;
                data[at] = red;
                data[at + 1] = code as u8;
                data[at + 2] = blue;
                data[at + 3] = alpha;
                if let Some(c) = info.cache.as_mut() {
                    c.insert([red, code as u8, blue, alpha]);
                }
                index += 1;
            } else if code < 256 + 24 {
                let length = self.copy_value(code - 256)?;
                let dist_symbol = info.groups[group][DIST].read_symbol(&mut self.br)?;
                let dist_code = self.copy_value(dist_symbol)?;
                let dist = if dist_code > 120 {
                    webp_codes::distance(width, dist_code as u64, 0, 0) as usize
                } else {
                    let (dx8, dy) = DISTANCE_MAP[dist_code - 1];
                    webp_codes::distance(width, dist_code as u64, dx8, dy) as usize
                };
                if index < dist || num_values - index < length {
                    return Err(DecodingError::BitStreamError);
                }
                let mut i = 0;
                while i < length * 4 {
                    data[index * 4 + i] = data[index * 4 + i - dist * 4];
                    i += 1;
                }
                if dist != 1 {
                    if let Some(c) = info.cache.as_mut() {
                        let mut p = 0;
                        while p < length {
                            let at = (index + p) * 4;
                            c.insert([data[at], data[at + 1], data[at + 2], data[at + 3]]);
                            p += 1;
                        }
                    }
                }
                index += length;
            } else {
                let c = match info.cache.as_mut() {
                    Some(c) => c,
                    None => return Err(DecodingError::BitStreamError),
                };
                let color = c.colors[(code - 280) as usize];
                let at = index * 4;
                data[at..at + 4].copy_from_slice(&color);
                index += 1;
                if index < next_block_start {
                    if let Some((bits, code)) = info.groups[group][GREEN].peek_symbol(&self.br) {
                        if code >= 280 {
                            self.br.consume(bits)?;
                            let color = c.colors[(code - 280) as usize];
                            let at = index * 4;
                            data[at..at + 4].copy_from_slice(&color);
                            index += 1;
                        }
                    }
                }
            }
        }
        Ok(())
    }
}
