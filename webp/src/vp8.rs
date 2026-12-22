// Copyright 2026 The image-webp-rattle Authors
// SPDX-License-Identifier: GPL-3.0-only
//! VP8 key frames (RFC 6386), decoded as `image-webp` 0.2.5 decodes them: the frame header, the partitions, the
//! quantizers, the modes, the coefficient tokens, the prediction of each macroblock and the loop filter over the
//! whole frame, then the conversion to RGB.
//!
//! This is Rust in Rattle's dialect with no contract. The arithmetic that decides the pixels is in the proved
//! `webp_lossy`: the boolean decoder's step, the inverse transforms, every prediction mode, the residue, the three
//! loop filters and the rows of RGB.

use crate::vp8_tables::*;
use crate::DecodingError;

fn eof() -> DecodingError {
    DecodingError::IoError(std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "stream ends early"))
}

/// `final_bytes_remaining` once the stream is used up.
const PAST_EOF: i8 = -14;

/// The boolean decoder of one partition. The bytes are read four at a time while four remain, then one at a time,
/// then one zero byte; a bit after that reads as 0 and makes the partition fail at its next check.
pub(crate) struct BoolDecoder {
    data: Vec<u8>,
    chunks_end: usize,
    pos: usize,
    final_bytes: [u8; 3],
    final_count: usize,
    final_remaining: i8,
    value: u64,
    range: u32,
    bit_count: i32,
}

impl BoolDecoder {
    pub(crate) fn new() -> BoolDecoder {
        BoolDecoder {
            data: Vec::new(),
            chunks_end: 0,
            pos: 0,
            final_bytes: [0; 3],
            final_count: 0,
            final_remaining: PAST_EOF,
            value: 0,
            range: 255,
            bit_count: -8,
        }
    }

    pub(crate) fn init(&mut self, data: &[u8]) {
        let len = data.len();
        let whole = len / 4 * 4;
        self.data = data[..whole].to_vec();
        self.chunks_end = whole;
        self.pos = 0;
        self.final_bytes = [0; 3];
        let mut i = 0;
        while whole + i < len {
            self.final_bytes[i] = data[whole + i];
            i += 1;
        }
        self.final_count = 0;
        self.final_remaining = (len - whole) as i8;
        self.value = 0;
        self.range = 255;
        self.bit_count = -8;
    }

    fn past_eof(&self) -> bool {
        self.final_remaining == PAST_EOF
    }

    pub(crate) fn check(&self) -> Result<(), DecodingError> {
        if self.past_eof() {
            Err(DecodingError::BitStreamError)
        } else {
            Ok(())
        }
    }

    fn load_final(&mut self) {
        if self.final_remaining >= 1 {
            self.final_remaining -= 1;
            let byte = self.final_bytes[self.final_count];
            self.final_count += 1;
            self.value = (self.value << 8) | byte as u64;
            self.bit_count += 8;
        } else if self.final_remaining == 0 {
            self.final_remaining -= 1;
            self.value <<= 8;
            self.bit_count += 8;
        } else {
            self.final_remaining = PAST_EOF;
        }
    }

    pub(crate) fn read_bool(&mut self, prob: u8) -> bool {
        if self.bit_count < 0 {
            if self.pos + 4 <= self.chunks_end {
                let d = &self.data;
                let v = (d[self.pos] as u32) << 24
                    | (d[self.pos + 1] as u32) << 16
                    | (d[self.pos + 2] as u32) << 8
                    | d[self.pos + 3] as u32;
                self.pos += 4;
                self.value = (self.value << 32) | v as u64;
                self.bit_count += 32;
            } else {
                self.load_final();
                if self.past_eof() {
                    return false;
                }
            }
        }
        // The range stays in 128..=255 and a step starts with 0 to 39 bits counted; the test only states it.
        if self.range < 128 || self.range > 255 || self.bit_count < 0 || self.bit_count >= 64 {
            return false;
        }
        let (bit, value, range, count) = webp_lossy::bool_step(self.value, self.range, self.bit_count, prob);
        self.value = value;
        self.range = range;
        self.bit_count = count;
        bit
    }

    pub(crate) fn read_flag(&mut self) -> bool {
        self.read_bool(128)
    }

    pub(crate) fn read_literal(&mut self, n: u8) -> u8 {
        let mut v: u8 = 0;
        let mut i = 0;
        while i < n {
            let b = self.read_flag();
            v = (v << 1) + b as u8;
            i += 1;
        }
        v
    }

    pub(crate) fn read_optional_signed_value(&mut self, n: u8) -> i32 {
        if !self.read_flag() {
            return 0;
        }
        let magnitude = self.read_literal(n) as i32;
        if self.read_flag() {
            -magnitude
        } else {
            magnitude
        }
    }

    /// A value of a tree: a positive entry is the index of the next pair, any other entry is minus a value. The
    /// probability of pair `i / 2` is `probs[i / 2]`.
    pub(crate) fn read_tree(&mut self, tree: &[i8], probs: &[u8], start: usize) -> i8 {
        let mut i = start;
        loop {
            let b = self.read_bool(probs[i / 2]);
            let t = tree[i + b as usize];
            if t > 0 {
                i = t as usize;
            } else {
                return -t;
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Segment {
    ydc: i16,
    yac: i16,
    y2dc: i16,
    y2ac: i16,
    uvdc: i16,
    uvac: i16,
    delta_values: bool,
    quantizer_level: i8,
    loopfilter_level: i8,
}

const NO_SEGMENT: Segment = Segment {
    ydc: 0,
    yac: 0,
    y2dc: 0,
    y2ac: 0,
    uvdc: 0,
    uvac: 0,
    delta_values: false,
    quantizer_level: 0,
    loopfilter_level: 0,
};

/// The luma modes, as the tree gives them.
const LUMA_DC: u8 = 0;
const LUMA_V: u8 = 1;
const LUMA_H: u8 = 2;
const LUMA_TM: u8 = 3;
const LUMA_B: u8 = 4;

#[derive(Clone, Copy)]
struct MacroBlock {
    bpred: [u8; 16],
    luma_mode: u8,
    chroma_mode: u8,
    segment: u8,
    skipped: bool,
    non_zero_dct: bool,
}

#[derive(Clone, Copy)]
struct Context {
    bpred: [u8; 4],
    complexity: [u8; 9],
}

const NO_CONTEXT: Context = Context { bpred: [0; 4], complexity: [0; 9] };

/// The planes of the token probabilities.
const Y_AFTER_Y2: usize = 0;
const Y2: usize = 1;
const CHROMA: usize = 2;
const Y_WHOLE: usize = 3;

/// A decoded frame: the planes in whole macroblocks.
pub(crate) struct Frame {
    pub(crate) width: u16,
    pub(crate) height: u16,
    ybuf: Vec<u8>,
    ubuf: Vec<u8>,
    vbuf: Vec<u8>,
    mbw: usize,
    mbh: usize,
}

struct Decoder<'a> {
    data: &'a [u8],
    at: usize,
    b: BoolDecoder,
    mbw: usize,
    mbh: usize,
    width: u16,
    height: u16,
    ybuf: Vec<u8>,
    ubuf: Vec<u8>,
    vbuf: Vec<u8>,
    filter_simple: bool,
    filter_level: u8,
    sharpness: u8,
    segments_enabled: bool,
    segments_update_map: bool,
    segment: [Segment; 4],
    lf_adjust: bool,
    ref_delta: [i32; 4],
    mode_delta: [i32; 4],
    partitions: Vec<BoolDecoder>,
    num_partitions: usize,
    segment_probs: [u8; 3],
    token_probs: Vec<u8>,
    prob_skip: Option<u8>,
    top: Vec<Context>,
    left: Context,
    top_y: Vec<u8>,
    left_y: [u8; 17],
    top_u: Vec<u8>,
    left_u: [u8; 9],
    top_v: Vec<u8>,
    left_v: [u8; 9],
    macroblocks: Vec<MacroBlock>,
}

fn token_index(plane: usize, band: usize, ctx: usize) -> usize {
    ((plane * 8 + band) * 3 + ctx) * 11
}

fn dc_quant(index: i32) -> i16 {
    DC_QUANT[if index < 0 { 0 } else if index > 127 { 127 } else { index } as usize]
}

fn ac_quant(index: i32) -> i16 {
    AC_QUANT[if index < 0 { 0 } else if index > 127 { 127 } else { index } as usize]
}

/// The intra mode of a subblock that a luma mode stands for.
fn luma_intra(mode: u8) -> u8 {
    if mode == LUMA_V {
        B_VE_PRED as u8
    } else if mode == LUMA_H {
        B_HE_PRED as u8
    } else if mode == LUMA_TM {
        B_TM_PRED as u8
    } else {
        B_DC_PRED as u8
    }
}

impl<'a> Decoder<'a> {
    fn u8_at(&mut self) -> Result<u8, DecodingError> {
        if self.at >= self.data.len() {
            return Err(eof());
        }
        let v = self.data[self.at];
        self.at += 1;
        Ok(v)
    }

    fn u24_at(&mut self) -> Result<u32, DecodingError> {
        if self.at + 3 > self.data.len() {
            self.at = self.data.len();
            return Err(eof());
        }
        let d = self.data;
        let v = d[self.at] as u32 | (d[self.at + 1] as u32) << 8 | (d[self.at + 2] as u32) << 16;
        self.at += 3;
        Ok(v)
    }

    fn u16_at(&mut self) -> Result<u16, DecodingError> {
        let lo = self.u8_at()? as u16;
        let hi = self.u8_at()? as u16;
        Ok(lo | hi << 8)
    }

    /// The next `n` bytes, as `read_exact` reads them.
    fn bytes(&mut self, n: usize) -> Result<&'a [u8], DecodingError> {
        if n > self.data.len() - self.at {
            self.at = self.data.len();
            return Err(eof());
        }
        let d = self.data;
        let s = &d[self.at..self.at + n];
        self.at += n;
        Ok(s)
    }

    fn read_segment_updates(&mut self) -> Result<(), DecodingError> {
        self.segments_update_map = self.b.read_flag();
        let update_data = self.b.read_flag();
        if update_data {
            let mode = self.b.read_flag();
            let mut i = 0;
            while i < 4 {
                self.segment[i].delta_values = !mode;
                i += 1;
            }
            i = 0;
            while i < 4 {
                self.segment[i].quantizer_level = self.b.read_optional_signed_value(7) as i8;
                i += 1;
            }
            i = 0;
            while i < 4 {
                self.segment[i].loopfilter_level = self.b.read_optional_signed_value(6) as i8;
                i += 1;
            }
        }
        if self.segments_update_map {
            let mut i = 0;
            while i < 3 {
                let update = self.b.read_flag();
                self.segment_probs[i] = if update { self.b.read_literal(8) } else { 255 };
                i += 1;
            }
        }
        self.b.check()
    }

    fn read_loop_filter_adjustments(&mut self) -> Result<(), DecodingError> {
        if self.b.read_flag() {
            let mut i = 0;
            while i < 4 {
                self.ref_delta[i] = self.b.read_optional_signed_value(6);
                i += 1;
            }
            i = 0;
            while i < 4 {
                self.mode_delta[i] = self.b.read_optional_signed_value(6);
                i += 1;
            }
        }
        self.b.check()
    }

    fn init_partitions(&mut self, n: usize) -> Result<(), DecodingError> {
        if n > 1 {
            let sizes = self.bytes(3 * n - 3)?;
            let mut i = 0;
            while i + 1 < n {
                let size = sizes[3 * i] as usize | (sizes[3 * i + 1] as usize) << 8 | (sizes[3 * i + 2] as usize) << 16;
                let part = self.bytes(size)?;
                self.partitions[i].init(part);
                i += 1;
            }
        }
        let d = self.data;
        let rest = &d[self.at..];
        self.at = d.len();
        self.partitions[n - 1].init(rest);
        Ok(())
    }

    fn read_quantization_indices(&mut self) -> Result<(), DecodingError> {
        let yac_abs = self.b.read_literal(7) as i16;
        let ydc_delta = self.b.read_optional_signed_value(4);
        let y2dc_delta = self.b.read_optional_signed_value(4);
        let y2ac_delta = self.b.read_optional_signed_value(4);
        let uvdc_delta = self.b.read_optional_signed_value(4);
        let uvac_delta = self.b.read_optional_signed_value(4);
        let n = if self.segments_enabled { 4 } else { 1 };
        let mut i = 0;
        while i < n {
            let base = if self.segments_enabled {
                if self.segment[i].delta_values {
                    self.segment[i].quantizer_level as i16 + yac_abs
                } else {
                    self.segment[i].quantizer_level as i16
                }
            } else {
                yac_abs
            } as i32;
            self.segment[i].ydc = dc_quant(base + ydc_delta);
            self.segment[i].yac = ac_quant(base);
            self.segment[i].y2dc = dc_quant(base + y2dc_delta) * 2;
            self.segment[i].y2ac = (ac_quant(base + y2ac_delta) as i32 * 155 / 100) as i16;
            self.segment[i].uvdc = dc_quant(base + uvdc_delta);
            self.segment[i].uvac = ac_quant(base + uvac_delta);
            if self.segment[i].y2ac < 8 {
                self.segment[i].y2ac = 8;
            }
            if self.segment[i].uvdc > 132 {
                self.segment[i].uvdc = 132;
            }
            i += 1;
        }
        self.b.check()
    }

    fn update_token_probabilities(&mut self) -> Result<(), DecodingError> {
        let mut i = 0;
        while i < 4 {
            let mut j = 0;
            while j < 8 {
                let mut k = 0;
                while k < 3 {
                    let mut t = 0;
                    while t < 11 {
                        if self.b.read_bool(COEFF_UPDATE_PROBS[i][j][k][t]) {
                            let v = self.b.read_literal(8);
                            self.token_probs[token_index(i, j, k) + t] = v;
                        }
                        t += 1;
                    }
                    k += 1;
                }
                j += 1;
            }
            i += 1;
        }
        self.b.check()
    }

    fn read_frame_header(&mut self) -> Result<(), DecodingError> {
        let tag = self.u24_at()?;
        if tag & 1 != 0 {
            return Err(DecodingError::UnsupportedFeature("non-keyframe frames"));
        }
        let first_partition_size = (tag >> 5) as usize;
        let magic = self.bytes(3)?;
        if magic[0] != 0x9d || magic[1] != 0x01 || magic[2] != 0x2a {
            return Err(DecodingError::Vp8MagicInvalid([magic[0], magic[1], magic[2]]));
        }
        let w = self.u16_at()?;
        let h = self.u16_at()?;
        self.width = w & 0x3fff;
        self.height = h & 0x3fff;
        self.mbw = (self.width as usize + 15) / 16;
        self.mbh = (self.height as usize + 15) / 16;
        self.top = vec![NO_CONTEXT; self.mbw];
        self.left = NO_CONTEXT;
        self.ybuf = vec![0u8; self.mbw * 16 * self.mbh * 16];
        self.ubuf = vec![0u8; self.mbw * 8 * self.mbh * 8];
        self.vbuf = vec![0u8; self.mbw * 8 * self.mbh * 8];
        self.top_y = vec![127u8; self.width as usize + 4 + 16];
        self.left_y = [129; 17];
        self.top_u = vec![127u8; 8 * self.mbw];
        self.left_u = [129; 9];
        self.top_v = vec![127u8; 8 * self.mbw];
        self.left_v = [129; 9];
        let first = self.bytes(first_partition_size)?;
        self.b.init(first);
        let color_space = self.b.read_literal(1);
        let _pixel_type = self.b.read_literal(1);
        if color_space != 0 {
            return Err(DecodingError::ColorSpaceInvalid(color_space));
        }
        self.segments_enabled = self.b.read_flag();
        if self.segments_enabled {
            self.read_segment_updates()?;
        }
        self.filter_simple = self.b.read_flag();
        self.filter_level = self.b.read_literal(6);
        self.sharpness = self.b.read_literal(3);
        self.lf_adjust = self.b.read_flag();
        if self.lf_adjust {
            self.read_loop_filter_adjustments()?;
        }
        let num_partitions = 1usize << self.b.read_literal(2);
        self.b.check()?;
        self.num_partitions = num_partitions;
        self.init_partitions(num_partitions)?;
        self.read_quantization_indices()?;
        let _refresh_entropy_probs = self.b.read_literal(1);
        self.update_token_probabilities()?;
        let mb_no_skip_coeff = self.b.read_literal(1);
        self.prob_skip = if mb_no_skip_coeff == 1 { Some(self.b.read_literal(8)) } else { None };
        self.b.check()
    }

    fn read_macroblock_header(&mut self, mbx: usize) -> Result<MacroBlock, DecodingError> {
        let mut mb = MacroBlock {
            bpred: [0; 16],
            luma_mode: LUMA_DC,
            chroma_mode: 0,
            segment: 0,
            skipped: false,
            non_zero_dct: false,
        };
        if self.segments_enabled && self.segments_update_map {
            let probs = self.segment_probs;
            mb.segment = self.b.read_tree(&SEGMENT_ID_TREE, &probs, 0) as u8;
        }
        mb.skipped = match self.prob_skip {
            Some(prob) => self.b.read_bool(prob),
            None => false,
        };
        mb.luma_mode = self.b.read_tree(&KEYFRAME_YMODE_TREE, &KEYFRAME_YMODE_PROBS, 0) as u8;
        if mb.luma_mode == LUMA_B {
            let mut y = 0;
            while y < 4 {
                let mut x = 0;
                while x < 4 {
                    let top = self.top[mbx].bpred[x] as usize;
                    let left = self.left.bpred[y] as usize;
                    let mode = self.b.read_tree(&KEYFRAME_BPRED_MODE_TREE, &KEYFRAME_BPRED_MODE_PROBS[top][left], 0) as u8;
                    mb.bpred[x + y * 4] = mode;
                    self.top[mbx].bpred[x] = mode;
                    self.left.bpred[y] = mode;
                    x += 1;
                }
                y += 1;
            }
        } else {
            let mode = luma_intra(mb.luma_mode);
            let mut i = 0;
            while i < 4 {
                mb.bpred[12 + i] = mode;
                self.left.bpred[i] = mode;
                i += 1;
            }
        }
        mb.chroma_mode = self.b.read_tree(&KEYFRAME_UV_MODE_TREE, &KEYFRAME_UV_MODE_PROBS, 0) as u8;
        let mut i = 0;
        while i < 4 {
            self.top[mbx].bpred[i] = mb.bpred[12 + i];
            i += 1;
        }
        self.b.check()?;
        Ok(mb)
    }

    /// The tokens of one block into `block`, dequantized and in raster order. Whether the block has a token other
    /// than the end of block.
    fn read_coefficients(&mut self, block: &mut [i32; 16], p: usize, plane: usize, complexity: usize, dcq: i16, acq: i16) -> Result<bool, DecodingError> {
        let first = if plane == Y_AFTER_Y2 { 1 } else { 0 };
        let mut ctx = complexity;
        let mut has_coefficients = false;
        let mut skip = false;
        let mut i = first;
        while i < 16 {
            let band = COEFF_BANDS[i] as usize;
            let base = token_index(plane, band, ctx);
            let probs = &self.token_probs[base..base + 11];
            let token = self.partitions[p].read_tree(&DCT_TOKEN_TREE, probs, if skip { 2 } else { 0 });
            if token == DCT_EOB {
                break;
            }
            if token == DCT_0 {
                skip = true;
                has_coefficients = true;
                ctx = 0;
                i += 1;
                continue;
            }
            let mut abs_value = if token <= DCT_4 {
                token as i32
            } else {
                let cat = (token - DCT_CAT1) as usize;
                let mut extra: i32 = 0;
                let mut t = 0;
                while t < 12 && PROB_DCT_CAT[cat][t] != 0 {
                    let b = self.partitions[p].read_bool(PROB_DCT_CAT[cat][t]);
                    extra = extra + extra + b as i32;
                    t += 1;
                }
                DCT_CAT_BASE[cat] as i32 + extra
            };
            skip = false;
            ctx = if abs_value == 0 { 0 } else if abs_value == 1 { 1 } else { 2 };
            if self.partitions[p].read_flag() {
                abs_value = -abs_value;
            }
            let zigzag = ZIGZAG[i] as usize;
            block[zigzag] = abs_value * if zigzag > 0 { acq as i32 } else { dcq as i32 };
            has_coefficients = true;
            i += 1;
        }
        self.partitions[p].check()?;
        Ok(has_coefficients)
    }

    fn read_residual_data(&mut self, mb: &mut MacroBlock, mbx: usize, p: usize) -> Result<Vec<i32>, DecodingError> {
        let s = self.segment[mb.segment as usize];
        let mut blocks = vec![0i32; 384];
        let mut plane = if mb.luma_mode == LUMA_B { Y_WHOLE } else { Y2 };
        if plane == Y2 {
            let complexity = (self.top[mbx].complexity[0] + self.left.complexity[0]) as usize;
            let mut block = [0i32; 16];
            let n = self.read_coefficients(&mut block, p, plane, complexity, s.y2dc, s.y2ac)?;
            self.left.complexity[0] = n as u8;
            self.top[mbx].complexity[0] = n as u8;
            webp_lossy::iwht4x4(&mut block);
            let mut k = 0;
            while k < 16 {
                blocks[16 * k] = block[k];
                k += 1;
            }
            plane = Y_AFTER_Y2;
        }
        let mut y = 0;
        while y < 4 {
            let mut left = self.left.complexity[y + 1];
            let mut x = 0;
            while x < 4 {
                let i = x + y * 4;
                let mut block = [0i32; 16];
                let mut k = 0;
                while k < 16 {
                    block[k] = blocks[i * 16 + k];
                    k += 1;
                }
                let complexity = (self.top[mbx].complexity[x + 1] + left) as usize;
                let n = self.read_coefficients(&mut block, p, plane, complexity, s.ydc, s.yac)?;
                if block[0] != 0 || n {
                    mb.non_zero_dct = true;
                    webp_lossy::idct4x4(&mut block);
                }
                k = 0;
                while k < 16 {
                    blocks[i * 16 + k] = block[k];
                    k += 1;
                }
                left = n as u8;
                self.top[mbx].complexity[x + 1] = n as u8;
                x += 1;
            }
            self.left.complexity[y + 1] = left;
            y += 1;
        }
        let mut j = 5;
        while j <= 7 {
            let mut y = 0;
            while y < 2 {
                let mut left = self.left.complexity[y + j];
                let mut x = 0;
                while x < 2 {
                    let i = x + y * 2 + if j == 5 { 16 } else { 20 };
                    let mut block = [0i32; 16];
                    let complexity = (self.top[mbx].complexity[x + j] + left) as usize;
                    let n = self.read_coefficients(&mut block, p, CHROMA, complexity, s.uvdc, s.uvac)?;
                    if block[0] != 0 || n {
                        mb.non_zero_dct = true;
                        webp_lossy::idct4x4(&mut block);
                    }
                    let mut k = 0;
                    while k < 16 {
                        blocks[i * 16 + k] = block[k];
                        k += 1;
                    }
                    left = n as u8;
                    self.top[mbx].complexity[x + j] = n as u8;
                    x += 1;
                }
                self.left.complexity[y + j] = left;
                y += 1;
            }
            j += 2;
        }
        Ok(blocks)
    }

    fn intra_predict_luma(&mut self, mbx: usize, mby: usize, mb: &MacroBlock, resdata: &[i32]) {
        let stride = 21;
        let mut ws = luma_border(mbx, mby, self.mbw, &self.top_y, &self.left_y);
        if mb.luma_mode == LUMA_B {
            let mut sby = 0;
            while sby < 4 {
                let mut sbx = 0;
                while sbx < 4 {
                    let i = sbx + sby * 4;
                    let y0 = sby * 4 + 1;
                    let x0 = sbx * 4 + 1;
                    let mut e = [0u8; 13];
                    let mut k = 0;
                    while k < 4 {
                        e[3 - k] = ws[(y0 + k) * stride + x0 - 1];
                        k += 1;
                    }
                    e[4] = ws[(y0 - 1) * stride + x0 - 1];
                    k = 0;
                    while k < 8 {
                        e[5 + k] = ws[(y0 - 1) * stride + x0 + k];
                        k += 1;
                    }
                    let m = mb.bpred[i] as i8;
                    let pred = if m == B_TM_PRED {
                        webp_lossy::predict_tm(&e)
                    } else if m == B_VE_PRED {
                        webp_lossy::predict_ve(&e)
                    } else if m == B_HE_PRED {
                        webp_lossy::predict_he(&e)
                    } else if m == B_LD_PRED {
                        webp_lossy::predict_ld(&e)
                    } else if m == B_RD_PRED {
                        webp_lossy::predict_rd(&e)
                    } else if m == B_VR_PRED {
                        webp_lossy::predict_vr(&e)
                    } else if m == B_VL_PRED {
                        webp_lossy::predict_vl(&e)
                    } else if m == B_HD_PRED {
                        webp_lossy::predict_hd(&e)
                    } else if m == B_HU_PRED {
                        webp_lossy::predict_hu(&e)
                    } else {
                        webp_lossy::predict_dc4(&e)
                    };
                    put_block(&mut ws, stride, y0, x0, &pred);
                    add_block_residue(&mut ws, stride, y0, x0, resdata, i);
                    sbx += 1;
                }
                sby += 1;
            }
        } else {
            let above: [u8; 16] = [ws[1], ws[2], ws[3], ws[4], ws[5], ws[6], ws[7], ws[8], ws[9], ws[10], ws[11], ws[12], ws[13], ws[14], ws[15], ws[16]];
            let left: [u8; 16] = [ws[21], ws[42], ws[63], ws[84], ws[105], ws[126], ws[147], ws[168], ws[189], ws[210], ws[231], ws[252], ws[273], ws[294], ws[315], ws[336]];
            let pred = if mb.luma_mode == LUMA_V {
                webp_lossy::predict_v(16, &above)
            } else if mb.luma_mode == LUMA_H {
                webp_lossy::predict_h(16, &left)
            } else if mb.luma_mode == LUMA_TM {
                webp_lossy::predict_tm_block(16, &above, &left, ws[0])
            } else {
                webp_lossy::predict_dc(16, &above, &left, mby != 0, mbx != 0)
            };
            put_square(&mut ws, stride, 16, &pred);
            let mut i = 0;
            while i < 16 {
                add_block_residue(&mut ws, stride, 1 + (i / 4) * 4, 1 + (i % 4) * 4, resdata, i);
                i += 1;
            }
        }
        self.left_y[0] = ws[16];
        let mut i = 0;
        while i < 16 {
            self.left_y[i + 1] = ws[(i + 1) * stride + 16];
            self.top_y[mbx * 16 + i] = ws[16 * stride + 1 + i];
            i += 1;
        }
        let mw = self.mbw;
        let mut y = 0;
        while y < 16 {
            let mut x = 0;
            while x < 16 {
                self.ybuf[(mby * 16 + y) * mw * 16 + mbx * 16 + x] = ws[(1 + y) * stride + 1 + x];
                x += 1;
            }
            y += 1;
        }
    }

    fn intra_predict_chroma(&mut self, mbx: usize, mby: usize, mb: &MacroBlock, resdata: &[i32]) {
        let stride = 9;
        let mut uws = chroma_border(mbx, mby, &self.top_u, &self.left_u);
        let mut vws = chroma_border(mbx, mby, &self.top_v, &self.left_v);
        predict_chroma(&mut uws, mb.chroma_mode, mbx, mby);
        predict_chroma(&mut vws, mb.chroma_mode, mbx, mby);
        let mut y = 0;
        while y < 2 {
            let mut x = 0;
            while x < 2 {
                let i = x + y * 2;
                add_block_residue(&mut uws, stride, 1 + y * 4, 1 + x * 4, resdata, 16 + i);
                add_block_residue(&mut vws, stride, 1 + y * 4, 1 + x * 4, resdata, 20 + i);
                x += 1;
            }
            y += 1;
        }
        self.left_u[0] = uws[8];
        self.left_v[0] = vws[8];
        let mut i = 0;
        while i < 8 {
            self.left_u[i + 1] = uws[(i + 1) * stride + 8];
            self.left_v[i + 1] = vws[(i + 1) * stride + 8];
            self.top_u[mbx * 8 + i] = uws[8 * stride + 1 + i];
            self.top_v[mbx * 8 + i] = vws[8 * stride + 1 + i];
            i += 1;
        }
        let mw = self.mbw;
        let mut y = 0;
        while y < 8 {
            let mut x = 0;
            while x < 8 {
                let at = (mby * 8 + y) * mw * 8 + mbx * 8 + x;
                self.ubuf[at] = uws[(1 + y) * stride + 1 + x];
                self.vbuf[at] = vws[(1 + y) * stride + 1 + x];
                x += 1;
            }
            y += 1;
        }
    }

    fn filter_parameters(&self, mb: &MacroBlock) -> (u8, u8, u8) {
        let segment = self.segment[mb.segment as usize];
        let mut level = self.filter_level as i32;
        if level == 0 {
            return (0, 0, 0);
        }
        if self.segments_enabled {
            if segment.delta_values {
                level += segment.loopfilter_level as i32;
            } else {
                level = segment.loopfilter_level as i32;
            }
        }
        level = if level < 0 { 0 } else if level > 63 { 63 } else { level };
        if self.lf_adjust {
            level += self.ref_delta[0];
            if mb.luma_mode == LUMA_B {
                level += self.mode_delta[0];
            }
        }
        let level = (if level < 0 { 0 } else if level > 63 { 63 } else { level }) as u8;
        let mut interior = level;
        if self.sharpness > 0 {
            interior >>= if self.sharpness > 4 { 2 } else { 1 };
            if interior > 9 - self.sharpness {
                interior = 9 - self.sharpness;
            }
        }
        if interior == 0 {
            interior = 1;
        }
        let hev = if level >= 40 { 2 } else if level >= 15 { 1 } else { 0 };
        (level, interior, hev)
    }

    fn loop_filter(&mut self, mbx: usize, mby: usize, mb: &MacroBlock) {
        let luma_w = self.mbw * 16;
        let chroma_w = self.mbw * 8;
        let (level, interior, hev) = self.filter_parameters(mb);
        if level == 0 {
            return;
        }
        let mbedge = (level + 2) * 2 + interior;
        let subedge = level * 2 + interior;
        let inner = mb.luma_mode == LUMA_B || (!mb.skipped && mb.non_zero_dct);
        let simple = self.filter_simple;
        if mbx > 0 {
            let x0 = mbx * 16;
            let mut y = 0;
            while y < 16 {
                let at = (mby * 16 + y) * luma_w + x0 - 4;
                filter_across(&mut self.ybuf, at, 1, if simple { SIMPLE } else { WIDE }, hev, interior, mbedge);
                y += 1;
            }
            if !simple {
                let x0 = mbx * 8;
                let mut y = 0;
                while y < 8 {
                    let at = (mby * 8 + y) * chroma_w + x0 - 4;
                    filter_across(&mut self.ubuf, at, 1, WIDE, hev, interior, mbedge);
                    filter_across(&mut self.vbuf, at, 1, WIDE, hev, interior, mbedge);
                    y += 1;
                }
            }
        }
        if inner {
            let mut x = 4;
            while x < 16 {
                let mut y = 0;
                while y < 16 {
                    let at = (mby * 16 + y) * luma_w + mbx * 16 + x - 4;
                    filter_across(&mut self.ybuf, at, 1, if simple { SIMPLE } else { INNER }, hev, interior, subedge);
                    y += 1;
                }
                x += 4;
            }
            if !simple {
                let mut y = 0;
                while y < 8 {
                    let at = (mby * 8 + y) * chroma_w + mbx * 8 + 4 - 4;
                    filter_across(&mut self.ubuf, at, 1, INNER, hev, interior, subedge);
                    filter_across(&mut self.vbuf, at, 1, INNER, hev, interior, subedge);
                    y += 1;
                }
            }
        }
        if mby > 0 {
            let mut x = 0;
            while x < 16 {
                let at = (mby * 16 - 4) * luma_w + mbx * 16 + x;
                filter_across(&mut self.ybuf, at, luma_w, if simple { SIMPLE } else { WIDE }, hev, interior, mbedge);
                x += 1;
            }
            if !simple {
                let mut x = 0;
                while x < 8 {
                    let at = (mby * 8 - 4) * chroma_w + mbx * 8 + x;
                    filter_across(&mut self.ubuf, at, chroma_w, WIDE, hev, interior, mbedge);
                    filter_across(&mut self.vbuf, at, chroma_w, WIDE, hev, interior, mbedge);
                    x += 1;
                }
            }
        }
        if inner {
            let mut y = 4;
            while y < 16 {
                let mut x = 0;
                while x < 16 {
                    let at = (mby * 16 + y - 4) * luma_w + mbx * 16 + x;
                    filter_across(&mut self.ybuf, at, luma_w, if simple { SIMPLE } else { INNER }, hev, interior, subedge);
                    x += 1;
                }
                y += 4;
            }
            if !simple {
                let mut x = 0;
                while x < 8 {
                    let at = (mby * 8 + 4 - 4) * chroma_w + mbx * 8 + x;
                    filter_across(&mut self.ubuf, at, chroma_w, INNER, hev, interior, subedge);
                    filter_across(&mut self.vbuf, at, chroma_w, INNER, hev, interior, subedge);
                    x += 1;
                }
            }
        }
    }
}

const SIMPLE: u8 = 0;
const INNER: u8 = 1;
const WIDE: u8 = 2;

/// Filters the eight pixels from `at` on, `step` apart, that straddle an edge.
fn filter_across(buf: &mut [u8], at: usize, step: usize, kind: u8, hev: u8, interior: u8, edge: u8) {
    let mut p = [0u8; 8];
    let mut k = 0;
    while k < 8 {
        p[k] = buf[at + k * step];
        k += 1;
    }
    if kind == SIMPLE {
        webp_lossy::simple_segment(edge, &mut p);
    } else if kind == INNER {
        webp_lossy::subblock_filter(hev, interior, edge, &mut p);
    } else {
        webp_lossy::macroblock_filter(hev, interior, edge, &mut p);
    }
    k = 0;
    while k < 8 {
        buf[at + k * step] = p[k];
        k += 1;
    }
}

/// The luma work area: a row of 21 above (16 and 4 to the right), a column of 16 to the left and the corner, with
/// the pixels to the right repeated at rows 4, 8 and 12 for the subblocks of the right column.
fn luma_border(mbx: usize, mby: usize, mbw: usize, top: &[u8], left: &[u8; 17]) -> Vec<u8> {
    let stride = 21;
    let mut ws = vec![0u8; 21 * 17];
    let mut i = 1;
    while i < stride {
        ws[i] = if mby == 0 {
            127
        } else if i <= 16 {
            top[mbx * 16 + i - 1]
        } else if mbx == mbw - 1 {
            top[mbx * 16 + 15]
        } else {
            top[mbx * 16 + i - 1]
        };
        i += 1;
    }
    i = 17;
    while i < stride {
        ws[4 * stride + i] = ws[i];
        ws[8 * stride + i] = ws[i];
        ws[12 * stride + i] = ws[i];
        i += 1;
    }
    i = 0;
    while i < 16 {
        ws[(i + 1) * stride] = if mbx == 0 { 129 } else { left[1 + i] };
        i += 1;
    }
    ws[0] = if mby == 0 {
        127
    } else if mbx == 0 {
        129
    } else {
        left[0]
    };
    ws
}

fn chroma_border(mbx: usize, mby: usize, top: &[u8], left: &[u8; 9]) -> Vec<u8> {
    let stride = 9;
    let mut ws = vec![0u8; 81];
    let mut i = 0;
    while i < 8 {
        ws[1 + i] = if mby == 0 { 127 } else { top[mbx * 8 + i] };
        ws[(i + 1) * stride] = if mbx == 0 { 129 } else { left[1 + i] };
        i += 1;
    }
    ws[0] = if mby == 0 {
        127
    } else if mbx == 0 {
        129
    } else {
        left[0]
    };
    ws
}

fn predict_chroma(ws: &mut [u8], mode: u8, mbx: usize, mby: usize) {
    let stride = 9;
    let above: [u8; 8] = [ws[1], ws[2], ws[3], ws[4], ws[5], ws[6], ws[7], ws[8]];
    let left: [u8; 8] = [ws[9], ws[18], ws[27], ws[36], ws[45], ws[54], ws[63], ws[72]];
    let pred = if mode == 1 {
        webp_lossy::predict_v(8, &above)
    } else if mode == 2 {
        webp_lossy::predict_h(8, &left)
    } else if mode == 3 {
        webp_lossy::predict_tm_block(8, &above, &left, ws[0])
    } else {
        webp_lossy::predict_dc(8, &above, &left, mby != 0, mbx != 0)
    };
    put_square(ws, stride, 8, &pred);
}

/// Writes a predicted block of n x n at row 1, column 1.
fn put_square(ws: &mut [u8], stride: usize, n: usize, pred: &[u8]) {
    let mut k = 0;
    while k < n * n {
        ws[(1 + k / n) * stride + 1 + k % n] = pred[k];
        k += 1;
    }
}

fn put_block(ws: &mut [u8], stride: usize, y0: usize, x0: usize, pred: &[u8; 16]) {
    let mut k = 0;
    while k < 16 {
        ws[(y0 + k / 4) * stride + x0 + k % 4] = pred[k];
        k += 1;
    }
}

/// Adds the residue of block `i` to the 4 x 4 pixels at `y0`, `x0`.
fn add_block_residue(ws: &mut [u8], stride: usize, y0: usize, x0: usize, resdata: &[i32], i: usize) {
    let mut pred = [0u8; 16];
    let mut res = [0i32; 16];
    let mut k = 0;
    while k < 16 {
        pred[k] = ws[(y0 + k / 4) * stride + x0 + k % 4];
        res[k] = resdata[i * 16 + k];
        k += 1;
    }
    let out = webp_lossy::add_residue(&pred, &res);
    k = 0;
    while k < 16 {
        ws[(y0 + k / 4) * stride + x0 + k % 4] = out[k];
        k += 1;
    }
}

/// Decodes a VP8 key frame from the data of a VP8 chunk.
pub(crate) fn decode_frame(data: &[u8]) -> Result<Frame, DecodingError> {
    let mut partitions = Vec::new();
    let mut i = 0;
    while i < 8 {
        partitions.push(BoolDecoder::new());
        i += 1;
    }
    let mut token_probs = vec![0u8; 4 * 8 * 3 * 11];
    let mut a = 0;
    while a < 4 {
        let mut b = 0;
        while b < 8 {
            let mut c = 0;
            while c < 3 {
                let mut t = 0;
                while t < 11 {
                    token_probs[token_index(a, b, c) + t] = COEFF_PROBS[a][b][c][t];
                    t += 1;
                }
                c += 1;
            }
            b += 1;
        }
        a += 1;
    }
    let mut d = Decoder {
        data,
        at: 0,
        b: BoolDecoder::new(),
        mbw: 0,
        mbh: 0,
        width: 0,
        height: 0,
        ybuf: Vec::new(),
        ubuf: Vec::new(),
        vbuf: Vec::new(),
        filter_simple: false,
        filter_level: 0,
        sharpness: 0,
        segments_enabled: false,
        segments_update_map: false,
        segment: [NO_SEGMENT; 4],
        lf_adjust: false,
        ref_delta: [0; 4],
        mode_delta: [0; 4],
        partitions,
        num_partitions: 1,
        segment_probs: [255; 3],
        token_probs,
        prob_skip: None,
        top: Vec::new(),
        left: NO_CONTEXT,
        top_y: Vec::new(),
        left_y: [129; 17],
        top_u: Vec::new(),
        left_u: [129; 9],
        top_v: Vec::new(),
        left_v: [129; 9],
        macroblocks: Vec::new(),
    };
    d.read_frame_header()?;
    let mut mby = 0;
    while mby < d.mbh {
        let p = mby % d.num_partitions;
        d.left = NO_CONTEXT;
        let mut mbx = 0;
        while mbx < d.mbw {
            let mut mb = d.read_macroblock_header(mbx)?;
            let blocks = if !mb.skipped {
                d.read_residual_data(&mut mb, mbx, p)?
            } else {
                if mb.luma_mode != LUMA_B {
                    d.left.complexity[0] = 0;
                    d.top[mbx].complexity[0] = 0;
                }
                let mut i = 1;
                while i < 9 {
                    d.left.complexity[i] = 0;
                    d.top[mbx].complexity[i] = 0;
                    i += 1;
                }
                vec![0i32; 384]
            };
            d.intra_predict_luma(mbx, mby, &mb, &blocks);
            d.intra_predict_chroma(mbx, mby, &mb, &blocks);
            d.macroblocks.push(mb);
            mbx += 1;
        }
        d.left_y = [129; 17];
        d.left_u = [129; 9];
        d.left_v = [129; 9];
        mby += 1;
    }
    let mut mby = 0;
    while mby < d.mbh {
        let mut mbx = 0;
        while mbx < d.mbw {
            let mb = d.macroblocks[mby * d.mbw + mbx];
            d.loop_filter(mbx, mby, &mb);
            mbx += 1;
        }
        mby += 1;
    }
    Ok(Frame { width: d.width, height: d.height, ybuf: d.ybuf, ubuf: d.ubuf, vbuf: d.vbuf, mbw: d.mbw, mbh: d.mbh })
}

impl Frame {
    /// The pixels as RGB (`bpp` 3) or into the first three bytes of each RGBA pixel (`bpp` 4), with the bilinear
    /// or the simple upsampling of the chroma.
    pub(crate) fn fill(&self, buf: &mut [u8], bpp: usize, bilinear: bool) {
        let width = self.width as usize;
        let height = self.height as usize;
        let bw = self.mbw * 16;
        let cbw = self.mbw * 8;
        let cw = (width + 1) / 2;
        let mut y = 0;
        while y < height {
            let yrow = &self.ybuf[y * bw..y * bw + width];
            let rgb = if bilinear {
                // Row 0 and the last row of an even height have one row of chroma; the others lie between two.
                let (near, far) = if y == 0 {
                    (0, 0)
                } else if y % 2 == 1 {
                    if y + 1 < height { ((y - 1) / 2, (y + 1) / 2) } else { ((height + 1) / 2 - 1, (height + 1) / 2 - 1) }
                } else {
                    (y / 2, y / 2 - 1)
                };
                let un = &self.ubuf[near * cbw..near * cbw + cw];
                let uf = &self.ubuf[far * cbw..far * cbw + cw];
                let vn = &self.vbuf[near * cbw..near * cbw + cw];
                let vf = &self.vbuf[far * cbw..far * cbw + cw];
                webp_lossy::fancy_row(yrow, un, uf, vn, vf)
            } else {
                let c = y / 2;
                let u = &self.ubuf[c * cbw..c * cbw + cw];
                let v = &self.vbuf[c * cbw..c * cbw + cw];
                webp_lossy::simple_row(yrow, u, v)
            };
            let mut x = 0;
            while x < width {
                let at = (y * width + x) * bpp;
                buf[at] = rgb[3 * x];
                buf[at + 1] = rgb[3 * x + 1];
                buf[at + 2] = rgb[3 * x + 2];
                x += 1;
            }
            y += 1;
        }
    }
}
