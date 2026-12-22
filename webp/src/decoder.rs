// Copyright 2026 The image-webp-rattle Authors
// SPDX-License-Identifier: GPL-3.0-only
//! The RIFF container of WebP: the simple lossless and lossy formats, and the extended format (VP8X) with its list
//! of chunks and the alpha of a lossy image in an ALPH chunk. An animated stream is refused.

use std::io::Read;

use crate::lossless::LosslessDecoder;
use crate::vp8;
use crate::DecodingError;

fn le32(b: &[u8], at: usize) -> Option<u32> {
    if at + 4 > b.len() {
        return None;
    }
    Some(b[at] as u32 | (b[at + 1] as u32) << 8 | (b[at + 2] as u32) << 16 | (b[at + 3] as u32) << 24)
}

fn fourcc(b: &[u8], at: usize) -> Option<[u8; 4]> {
    if at + 4 > b.len() {
        return None;
    }
    Some([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn eof() -> DecodingError {
    DecodingError::IoError(std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "stream ends early"))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Lossless,
    Lossy,
    Extended,
}

/// How the chroma of a lossy image is brought to the size of the luma.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UpsamplingMethod {
    /// Each pixel mixes the four nearest chroma samples, 9:3:3:1. The default.
    Bilinear,
    /// Each pixel takes the chroma sample that covers it.
    Simple,
}

/// Options of the decoder.
#[derive(Clone, Copy, Debug)]
pub struct WebPDecodeOptions {
    pub lossy_upsampling: UpsamplingMethod,
}

impl WebPDecodeOptions {
    pub fn new() -> WebPDecodeOptions {
        WebPDecodeOptions { lossy_upsampling: UpsamplingMethod::Bilinear }
    }
}

/// Where a chunk's data begins and ends in the stream, before the end is cut at the end of the stream.
#[derive(Clone, Copy)]
struct Range {
    start: u64,
    end: u64,
}

/// The chunks that an extended stream may hold, with the first range of each.
struct Chunks {
    vp8: Option<Range>,
    vp8l: Option<Range>,
    alph: Option<Range>,
    anim: Option<Range>,
    anmf: Option<Range>,
    exif: Option<Range>,
    xmp: Option<Range>,
}

impl Chunks {
    fn keep(&mut self, name: [u8; 4], range: Range) {
        if name == *b"VP8 " {
            first(&mut self.vp8, range);
        } else if name == *b"VP8L" {
            first(&mut self.vp8l, range);
        } else if name == *b"ALPH" {
            first(&mut self.alph, range);
        } else if name == *b"ANIM" {
            first(&mut self.anim, range);
        } else if name == *b"ANMF" {
            first(&mut self.anmf, range);
        } else if name == *b"EXIF" {
            first(&mut self.exif, range);
        } else if name == *b"XMP " {
            first(&mut self.xmp, range);
        }
    }
}

fn first(slot: &mut Option<Range>, range: Range) {
    if slot.is_none() {
        *slot = Some(range);
    }
}

/// A chunk header at `at`: its name, its size and its size rounded up to an even number.
fn chunk_header(b: &[u8], at: u64) -> Result<([u8; 4], u64, u64), DecodingError> {
    if at > b.len() as u64 {
        return Err(eof());
    }
    let name = fourcc(b, at as usize).ok_or_else(eof)?;
    let size = le32(b, at as usize + 4).ok_or_else(eof)?;
    let rounded = size.saturating_add(size & 1);
    Ok((name, size as u64, rounded as u64))
}

/// A WebP decoder over a whole stream.
pub struct WebPDecoder {
    data: Vec<u8>,
    width: u32,
    height: u32,
    has_alpha: bool,
    kind: Kind,
    animated: bool,
    chunks: Chunks,
    options: WebPDecodeOptions,
}

impl WebPDecoder {
    /// Reads the stream and its header.
    pub fn new<R: Read>(r: R) -> Result<WebPDecoder, DecodingError> {
        WebPDecoder::new_with_options(r, WebPDecodeOptions::new())
    }

    pub fn new_with_options<R: Read>(mut r: R, options: WebPDecodeOptions) -> Result<WebPDecoder, DecodingError> {
        let mut data = Vec::new();
        r.read_to_end(&mut data)?;
        let riff = fourcc(&data, 0).ok_or_else(eof)?;
        let riff_size = le32(&data, 4).ok_or_else(eof)? as u64;
        if riff != *b"RIFF" {
            return Err(DecodingError::ChunkHeaderInvalid(riff));
        }
        let webp = fourcc(&data, 8).ok_or_else(eof)?;
        if webp != *b"WEBP" {
            return Err(DecodingError::ChunkHeaderInvalid(webp));
        }
        let (chunk, size, rounded) = chunk_header(&data, 12)?;
        let start = 20usize;
        let whole = Range { start: start as u64, end: start as u64 + size };
        let mut d = WebPDecoder {
            width: 0,
            height: 0,
            has_alpha: false,
            kind: Kind::Lossless,
            animated: false,
            chunks: Chunks { vp8: None, vp8l: None, alph: None, anim: None, anmf: None, exif: None, xmp: None },
            options,
            data: Vec::new(),
        };
        if chunk == *b"VP8L" {
            if data.len() < start + 1 {
                return Err(eof());
            }
            let signature = data[start];
            if signature != 0x2f {
                return Err(DecodingError::LosslessSignatureInvalid(signature));
            }
            let header = le32(&data, start + 1).ok_or_else(eof)?;
            if header >> 29 != 0 {
                return Err(DecodingError::VersionNumberInvalid((header >> 29) as u8));
            }
            d.width = (header & 0x3fff) + 1;
            d.height = ((header >> 14) & 0x3fff) + 1;
            d.has_alpha = (header >> 28) & 1 != 0;
            d.chunks.vp8l = Some(whole);
        } else if chunk == *b"VP8 " {
            if data.len() < start + 3 {
                return Err(eof());
            }
            if data[start] & 1 != 0 {
                return Err(DecodingError::UnsupportedFeature("non-keyframe frames"));
            }
            if data.len() < start + 6 {
                return Err(eof());
            }
            if data[start + 3..start + 6] != [0x9d, 0x01, 0x2a] {
                return Err(DecodingError::Vp8MagicInvalid([data[start + 3], data[start + 4], data[start + 5]]));
            }
            if data.len() < start + 10 {
                return Err(eof());
            }
            d.width = (data[start + 6] as u32 | (data[start + 7] as u32) << 8) & 0x3fff;
            d.height = (data[start + 8] as u32 | (data[start + 9] as u32) << 8) & 0x3fff;
            if d.width == 0 || d.height == 0 {
                return Err(DecodingError::InconsistentImageSizes);
            }
            d.kind = Kind::Lossy;
            d.chunks.vp8 = Some(whole);
        } else if chunk == *b"VP8X" {
            d.read_extended(&data, start, rounded, riff_size)?;
        } else {
            return Err(DecodingError::ChunkHeaderInvalid(chunk));
        }
        d.data = data;
        Ok(d)
    }

    /// The VP8X header and the list of chunks after it, as `image-webp` reads them.
    fn read_extended(&mut self, data: &[u8], start: usize, rounded: u64, riff_size: u64) -> Result<(), DecodingError> {
        if data.len() < start + 10 {
            return Err(eof());
        }
        let flags = data[start];
        let alpha = flags & 0b0001_0000 != 0;
        let exif = flags & 0b0000_1000 != 0;
        let xmp = flags & 0b0000_0100 != 0;
        let animation = flags & 0b0000_0010 != 0;
        let width = (data[start + 4] as u32 | (data[start + 5] as u32) << 8 | (data[start + 6] as u32) << 16) + 1;
        let height = (data[start + 7] as u32 | (data[start + 8] as u32) << 8 | (data[start + 9] as u32) << 16) + 1;
        if width.checked_mul(height).is_none() {
            return Err(DecodingError::ImageTooLarge);
        }
        self.width = width;
        self.height = height;
        let mut position = start as u64 + rounded;
        let max_position = position + riff_size.saturating_sub(12);
        let mut lossy = false;
        while position < max_position {
            let (name, size, rounded) = match chunk_header(data, position) {
                Ok(h) => h,
                Err(_) => break,
            };
            let range = Range { start: position + 8, end: position + 8 + size };
            self.chunks.keep(name, range);
            if name == *b"ANMF" {
                if size < 24 {
                    return Err(DecodingError::InvalidChunkSize);
                }
                // The duration of the frame, then the header of its first chunk.
                le32_at(data, position + 8 + 12).ok_or_else(eof)?;
                if !lossy {
                    let (sub, _, _) = chunk_header(data, position + 8 + 16)?;
                    if sub == *b"VP8 " || sub == *b"ALPH" {
                        lossy = true;
                    }
                }
            }
            position += 8 + rounded;
        }
        let c = &self.chunks;
        if animation && (c.anim.is_none() || c.anmf.is_none())
            || exif && c.exif.is_none()
            || xmp && c.xmp.is_none()
            || !animation && c.vp8.is_some() == c.vp8l.is_some()
        {
            return Err(DecodingError::ChunkMissing);
        }
        if animation {
            return Err(DecodingError::UnsupportedFeature("animated images"));
        }
        // The first two chunks of the first frame stand for the image's own when it has none of that kind.
        if let Some(range) = self.chunks.anmf {
            let mut position = range.start + 16;
            let mut k = 0;
            while k < 2 {
                let (name, size, rounded) = chunk_header(data, position)?;
                self.chunks.keep(name, Range { start: position + 8, end: position + 8 + size });
                position += 8 + rounded;
                if position + 8 > range.end {
                    break;
                }
                k += 1;
            }
        }
        self.has_alpha = alpha;
        self.kind = Kind::Extended;
        Ok(())
    }

    pub fn dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// Whether the output has an alpha channel: four bytes a pixel, else three.
    pub fn has_alpha(&self) -> bool {
        self.has_alpha
    }

    pub fn is_lossy(&self) -> bool {
        self.chunks.vp8.is_some()
    }

    pub fn is_animated(&self) -> bool {
        self.animated
    }

    pub fn output_buffer_size(&self) -> Option<usize> {
        let per = if self.has_alpha { 4 } else { 3 };
        (self.width as usize).checked_mul(self.height as usize)?.checked_mul(per)
    }

    /// The bytes of a chunk, cut at the end of the stream.
    fn bytes_of(&self, range: Range) -> &[u8] {
        let len = self.data.len() as u64;
        let start = if range.start < len { range.start } else { len } as usize;
        let end = if range.end < len { range.end } else { len } as usize;
        &self.data[start..end]
    }

    /// Decodes the image into `buf`, which must hold `output_buffer_size()` bytes: RGBA if `has_alpha()`, else RGB.
    pub fn read_image(&mut self, buf: &mut [u8]) -> Result<(), DecodingError> {
        if Some(buf.len()) != self.output_buffer_size() {
            return Err(DecodingError::ImageTooLarge);
        }
        if let Some(range) = self.chunks.vp8l {
            let mut decoder = LosslessDecoder::new(self.bytes_of(range));
            if self.has_alpha {
                return decoder.decode_frame(self.width, self.height, buf);
            }
            let mut rgba = vec![0u8; self.width as usize * self.height as usize * 4];
            decoder.decode_frame(self.width, self.height, &mut rgba)?;
            let mut p = 0;
            while p < self.width as usize * self.height as usize {
                buf[3 * p] = rgba[4 * p];
                buf[3 * p + 1] = rgba[4 * p + 1];
                buf[3 * p + 2] = rgba[4 * p + 2];
                p += 1;
            }
            return Ok(());
        }
        let range = self.chunks.vp8.ok_or(DecodingError::ChunkMissing)?;
        let frame = vp8::decode_frame(self.bytes_of(range))?;
        if frame.width as u32 != self.width || frame.height as u32 != self.height {
            return Err(DecodingError::InconsistentImageSizes);
        }
        let bilinear = self.options.lossy_upsampling == UpsamplingMethod::Bilinear;
        if !self.has_alpha {
            frame.fill(buf, 3, bilinear);
            return Ok(());
        }
        frame.fill(buf, 4, bilinear);
        let range = self.chunks.alph.ok_or(DecodingError::ChunkMissing)?;
        let alpha = read_alpha(self.bytes_of(range), self.width as u16, self.height as u16)?;
        let mut i = 0;
        while i < alpha.len() {
            buf[i * 4 + 3] = alpha[i];
            i += 1;
        }
        Ok(())
    }
}

fn le32_at(b: &[u8], at: u64) -> Option<u32> {
    if at > b.len() as u64 {
        return None;
    }
    le32(b, at as usize)
}

/// The alpha of each pixel from an ALPH chunk: the info byte, then the filtered values, raw or as the green of a
/// lossless image with no header; then the filter is undone.
fn read_alpha(chunk: &[u8], width: u16, height: u16) -> Result<Vec<u8>, DecodingError> {
    if chunk.is_empty() {
        return Err(eof());
    }
    let info = chunk[0];
    let preprocessing = (info & 0b0011_0000) >> 4;
    let filtering = (info & 0b0000_1100) >> 2;
    let compression = info & 0b0000_0011;
    if preprocessing > 1 {
        return Err(DecodingError::InvalidAlphaPreprocessing);
    }
    if compression > 1 {
        return Err(DecodingError::InvalidCompressionMethod);
    }
    // The sizes are those of the frame, which are never 0 here.
    if width == 0 {
        return Err(DecodingError::InconsistentImageSizes);
    }
    let n = width as usize * height as usize;
    let rest = &chunk[1..];
    let data = if compression == 1 {
        let mut rgba = vec![0u8; n * 4];
        let mut decoder = LosslessDecoder::new(rest);
        decoder.decode_frame_with(width as u32, height as u32, true, &mut rgba)?;
        let mut green = vec![0u8; n];
        let mut i = 0;
        while i < n {
            green[i] = rgba[4 * i + 1];
            i += 1;
        }
        green
    } else {
        if rest.len() < n {
            return Err(eof());
        }
        rest[..n].to_vec()
    };
    Ok(webp_lossy::unfilter_alpha(filtering, width as usize, &data))
}
