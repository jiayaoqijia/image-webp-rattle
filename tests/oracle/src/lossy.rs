// Copyright 2026 The image-webp-rattle Authors
// SPDX-License-Identifier: GPL-3.0-only
//! Lossy WebP streams and what `image-webp` 0.2.5 decodes from each, with the bilinear and with the simple
//! upsampling. A quarter come from the crate's own lossy encoder, with and without alpha. The others come from a
//! writer here: a VP8 frame header written by a boolean encoder with every field drawn at random (segments and their
//! updates, both loop filters at every level and sharpness, the filter deltas, 1 to 8 partitions, the quantizer and
//! its deltas, updates of the token probabilities, the skip flag), then macroblock data drawn at random, which the
//! decoder reads as modes and tokens of every kind. Half sit in a VP8X container, most with an ALPH chunk: raw or
//! lossless, with each of the four filters, and some have a chunk past the end that their RIFF size gives. A sixth of
//! all streams are damaged or cut short.
use crate::{content, put, Rng};
use image_webp::{ColorType, EncoderParams, UpsamplingMethod, WebPDecodeOptions, WebPDecoder, WebPEncoder};
use std::io::Cursor;

pub const COEFF_UPDATE_PROBS: [[[[u8; 11]; 3]; 8]; 4] = [
    [
        [
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [176, 246, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [223, 241, 252, 255, 255, 255, 255, 255, 255, 255, 255],
            [249, 253, 253, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 244, 252, 255, 255, 255, 255, 255, 255, 255, 255],
            [234, 254, 254, 255, 255, 255, 255, 255, 255, 255, 255],
            [253, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 246, 254, 255, 255, 255, 255, 255, 255, 255, 255],
            [239, 253, 254, 255, 255, 255, 255, 255, 255, 255, 255],
            [254, 255, 254, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 248, 254, 255, 255, 255, 255, 255, 255, 255, 255],
            [251, 255, 254, 255, 255, 255, 255, 255, 255, 255, 255],
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 253, 254, 255, 255, 255, 255, 255, 255, 255, 255],
            [251, 254, 254, 255, 255, 255, 255, 255, 255, 255, 255],
            [254, 255, 254, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 254, 253, 255, 254, 255, 255, 255, 255, 255, 255],
            [250, 255, 254, 255, 254, 255, 255, 255, 255, 255, 255],
            [254, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
    ],
    [
        [
            [217, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [225, 252, 241, 253, 255, 255, 254, 255, 255, 255, 255],
            [234, 250, 241, 250, 253, 255, 253, 254, 255, 255, 255],
        ],
        [
            [255, 254, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [223, 254, 254, 255, 255, 255, 255, 255, 255, 255, 255],
            [238, 253, 254, 254, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 248, 254, 255, 255, 255, 255, 255, 255, 255, 255],
            [249, 254, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 253, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [247, 254, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 253, 254, 255, 255, 255, 255, 255, 255, 255, 255],
            [252, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 254, 254, 255, 255, 255, 255, 255, 255, 255, 255],
            [253, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 254, 253, 255, 255, 255, 255, 255, 255, 255, 255],
            [250, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [254, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
    ],
    [
        [
            [186, 251, 250, 255, 255, 255, 255, 255, 255, 255, 255],
            [234, 251, 244, 254, 255, 255, 255, 255, 255, 255, 255],
            [251, 251, 243, 253, 254, 255, 254, 255, 255, 255, 255],
        ],
        [
            [255, 253, 254, 255, 255, 255, 255, 255, 255, 255, 255],
            [236, 253, 254, 255, 255, 255, 255, 255, 255, 255, 255],
            [251, 253, 253, 254, 254, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 254, 254, 255, 255, 255, 255, 255, 255, 255, 255],
            [254, 254, 254, 255, 255, 255, 255, 255, 255, 255, 255],
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 254, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [254, 254, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [254, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [254, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
    ],
    [
        [
            [248, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [250, 254, 252, 254, 255, 255, 255, 255, 255, 255, 255],
            [248, 254, 249, 253, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 253, 253, 255, 255, 255, 255, 255, 255, 255, 255],
            [246, 253, 253, 255, 255, 255, 255, 255, 255, 255, 255],
            [252, 254, 251, 254, 254, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 254, 252, 255, 255, 255, 255, 255, 255, 255, 255],
            [248, 254, 253, 255, 255, 255, 255, 255, 255, 255, 255],
            [253, 255, 254, 254, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 251, 254, 255, 255, 255, 255, 255, 255, 255, 255],
            [245, 251, 254, 255, 255, 255, 255, 255, 255, 255, 255],
            [253, 253, 254, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 251, 253, 255, 255, 255, 255, 255, 255, 255, 255],
            [252, 253, 254, 255, 255, 255, 255, 255, 255, 255, 255],
            [255, 254, 255, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 252, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [249, 255, 254, 255, 255, 255, 255, 255, 255, 255, 255],
            [255, 255, 254, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 255, 253, 255, 255, 255, 255, 255, 255, 255, 255],
            [250, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
        [
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [254, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
            [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255],
        ],
    ],
];

// Section 13.5
// Default Probabilities for tokens
/// The boolean encoder of RFC 6386, section 7.3.
struct BoolW {
    out: Vec<u8>,
    range: u32,
    bottom: u32,
    bit_count: i32,
}

impl BoolW {
    fn new() -> BoolW {
        BoolW { out: Vec::new(), range: 255, bottom: 0, bit_count: 24 }
    }
    fn carry(&mut self) {
        let mut i = self.out.len();
        while i > 0 {
            i -= 1;
            if self.out[i] == 255 {
                self.out[i] = 0;
            } else {
                self.out[i] += 1;
                break;
            }
        }
    }
    fn put(&mut self, prob: u8, v: bool) {
        let split = 1 + (((self.range - 1) * prob as u32) >> 8);
        if v {
            self.bottom = self.bottom.wrapping_add(split);
            self.range -= split;
        } else {
            self.range = split;
        }
        while self.range < 128 {
            self.range <<= 1;
            if self.bottom & (1 << 31) != 0 {
                self.carry();
            }
            self.bottom <<= 1;
            self.bit_count -= 1;
            if self.bit_count == 0 {
                self.out.push((self.bottom >> 24) as u8);
                self.bottom &= (1 << 24) - 1;
                self.bit_count = 8;
            }
        }
    }
    fn flag(&mut self, v: bool) {
        self.put(128, v);
    }
    fn lit(&mut self, v: u64, n: u32) {
        for i in (0..n).rev() {
            self.flag((v >> i) & 1 == 1);
        }
    }
    fn signed(&mut self, rng: &mut Rng, n: u32) {
        let on = rng.coin(2);
        self.flag(on);
        if on {
            self.lit(rng.below(1 << n), n);
            self.flag(rng.coin(2));
        }
    }
    fn finish(mut self) -> Vec<u8> {
        let mut c = self.bit_count;
        let mut v = self.bottom;
        if v & (1u32 << (32 - c)) != 0 {
            self.carry();
        }
        v = v.wrapping_shl((c & 7) as u32);
        c >>= 3;
        while c > 0 {
            v = v.wrapping_shl(8);
            c -= 1;
        }
        for _ in 0..4 {
            self.out.push((v >> 24) as u8);
            v <<= 8;
        }
        self.out
    }
}

/// The decoder of RFC 6386, section 7.3, to check the encoder above.
fn read_back(data: &[u8], probs: &[u8]) -> Vec<bool> {
    let byte = |i: usize| if i < data.len() { data[i] as u32 } else { 0 };
    let mut value = (byte(0) << 8) | byte(1);
    let mut next = 2;
    let (mut range, mut count) = (255u32, 0);
    let mut out = Vec::new();
    for &p in probs {
        let split = 1 + (((range - 1) * p as u32) >> 8);
        let big = split << 8;
        if value >= big {
            out.push(true);
            range -= split;
            value -= big;
        } else {
            out.push(false);
            range = split;
        }
        while range < 128 {
            value <<= 1;
            range <<= 1;
            count += 1;
            if count == 8 {
                count = 0;
                value |= byte(next);
                next += 1;
            }
        }
    }
    out
}

fn self_test(rng: &mut Rng) {
    for _ in 0..200 {
        let n = 1 + rng.below(3000) as usize;
        let probs: Vec<u8> = (0..n).map(|_| 1 + rng.below(255) as u8).collect();
        let bits: Vec<bool> = probs.iter().map(|&p| rng.below(256) >= p as u64).collect();
        let mut w = BoolW::new();
        for (&p, &b) in probs.iter().zip(&bits) {
            w.put(p, b);
        }
        let mut data = w.finish();
        data.extend((0..8).map(|_| rng.below(256) as u8));
        assert_eq!(read_back(&data, &probs), bits, "the boolean encoder disagrees with RFC 6386");
    }
}

/// Bytes that are random with chance `1 / dense`, else 0, so that the tokens run from all end of block to dense.
fn noise(rng: &mut Rng, n: usize, dense: u64) -> Vec<u8> {
    (0..n).map(|_| if rng.coin(dense) { rng.below(256) as u8 } else { 0 }).collect()
}

/// A VP8 key frame: a header with random fields, then random data for the modes and the tokens.
fn vp8_frame(rng: &mut Rng, width: usize, height: usize) -> Vec<u8> {
    let mbs = ((width + 15) / 16) * ((height + 15) / 16);
    let mut e = BoolW::new();
    e.lit(rng.coin(40) as u64, 1);
    e.lit(rng.below(2), 1);
    let segments = rng.coin(2);
    e.flag(segments);
    if segments {
        let map = !rng.coin(4);
        let data = !rng.coin(4);
        e.flag(map);
        e.flag(data);
        if data {
            e.flag(rng.coin(2));
            for _ in 0..4 {
                e.signed(rng, 7);
            }
            for _ in 0..4 {
                e.signed(rng, 6);
            }
        }
        if map {
            for _ in 0..3 {
                let on = rng.coin(2);
                e.flag(on);
                if on {
                    e.lit(rng.below(256), 8);
                }
            }
        }
    }
    e.flag(rng.coin(2));
    e.lit(if rng.coin(6) { 0 } else { rng.below(64) }, 6);
    e.lit(rng.below(8), 3);
    let adjust = rng.coin(2);
    e.flag(adjust);
    if adjust {
        let update = !rng.coin(4);
        e.flag(update);
        if update {
            for _ in 0..8 {
                e.signed(rng, 6);
            }
        }
    }
    let log2 = rng.below(4);
    e.lit(log2, 2);
    e.lit(rng.below(128), 7);
    for _ in 0..5 {
        e.signed(rng, 4);
    }
    e.lit(rng.below(2), 1);
    let rate = [1000, 60, 8][rng.below(3) as usize];
    for i in 0..4 {
        for j in 0..8 {
            for k in 0..3 {
                for t in 0..11 {
                    let on = rng.coin(rate);
                    e.put(COEFF_UPDATE_PROBS[i][j][k][t], on);
                    if on {
                        e.lit(rng.below(256), 8);
                    }
                }
            }
        }
    }
    let skip = rng.coin(2);
    e.lit(skip as u64, 1);
    if skip {
        e.lit(rng.below(256), 8);
    }
    let mut first = e.finish();
    let modes = if rng.coin(12) { rng.below(1 + mbs as u64 * 4) as usize } else { mbs * 8 + 16 };
    let d = if rng.coin(5) { 3 } else { 1 };
    first.extend(noise(rng, modes, d));
    let parts = 1usize << log2;
    let dense = [1, 2, 4, 16, 1000][rng.below(5) as usize];
    let per = if rng.coin(10) { rng.below(1 + mbs as u64 * 40) as usize / parts } else { (mbs * 400 + 64) / parts };
    let mut out = Vec::new();
    let size = first.len() as u32;
    let tag = (size << 5) | ((rng.below(8) as u32) << 1) | ((rng.below(2) as u32) << 4);
    out.extend_from_slice(&tag.to_le_bytes()[..3]);
    out.extend_from_slice(&[0x9d, 0x01, 0x2a]);
    out.extend_from_slice(&((width as u16) | ((rng.below(4) as u16) << 14)).to_le_bytes());
    out.extend_from_slice(&((height as u16) | ((rng.below(4) as u16) << 14)).to_le_bytes());
    out.extend_from_slice(&first);
    let datas: Vec<Vec<u8>> = (0..parts).map(|_| { let n = per + rng.below(64) as usize; noise(rng, n, dense) }).collect();
    for d in &datas[..parts - 1] {
        out.extend_from_slice(&(d.len() as u32).to_le_bytes()[..3]);
    }
    for d in &datas {
        out.extend_from_slice(d);
    }
    out
}

fn chunk(out: &mut Vec<u8>, name: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(name);
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(data);
    if data.len() % 2 == 1 {
        out.push(0);
    }
}

fn riff(body: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(body.len() as u32 + 4).to_le_bytes());
    out.extend_from_slice(b"WEBP");
    out.extend_from_slice(body);
    out
}

/// Alpha as the green of a lossless image with no header, from the crate's lossless encoder.
fn lossless_alpha(rng: &mut Rng, width: usize, height: usize) -> Vec<u8> {
    let px = content(rng, width * height);
    let gray: Vec<u8> = px.iter().map(|p| p[1]).collect();
    let mut out = Vec::new();
    let mut e = WebPEncoder::new(&mut out);
    let mut params = EncoderParams::default();
    params.use_predictor_transform = rng.coin(2);
    e.set_params(params);
    e.encode(&gray, width as u32, height as u32, ColorType::L8).unwrap();
    out[25..].to_vec()
}

fn alph(rng: &mut Rng, width: usize, height: usize) -> Vec<u8> {
    let pre = if rng.coin(30) { 2 + rng.below(2) } else { rng.below(2) };
    let comp = if rng.coin(30) { 2 + rng.below(2) } else { rng.below(2) };
    let mut out = vec![((pre << 4) | (rng.below(4) << 2) | comp) as u8];
    if comp == 1 {
        out.extend(lossless_alpha(rng, width, height));
    } else {
        let n = width * height;
        let n = if rng.coin(20) { rng.below(n as u64 + 1) as usize } else { n };
        let d = if rng.coin(2) { 1 } else { 6 };
        out.extend(noise(rng, n, d));
    }
    out
}

fn handmade(rng: &mut Rng) -> Vec<u8> {
    let width = if rng.coin(60) { 0 } else if rng.coin(8) { 1 + rng.below(260) } else { 1 + rng.below(80) } as usize;
    let height = if rng.coin(60) { 0 } else if rng.coin(8) { 1 + rng.below(200) } else { 1 + rng.below(80) } as usize;
    let frame = vp8_frame(rng, width, height);
    if rng.coin(2) {
        let mut body = Vec::new();
        chunk(&mut body, b"VP8 ", &frame);
        return riff(&body);
    }
    let alpha = !rng.coin(4);
    let exif = rng.coin(10);
    let xmp = rng.coin(10);
    let flags = (alpha as u8) << 4 | (exif as u8) << 3 | (xmp as u8) << 2 | (rng.coin(10) as u8) << 5;
    let (cw, ch) = if rng.coin(20) { (width + 1, height) } else { (width.max(1), height.max(1)) };
    let mut x = vec![flags, 0, 0, 0];
    x.extend_from_slice(&(cw as u32 - 1).to_le_bytes()[..3]);
    x.extend_from_slice(&(ch as u32 - 1).to_le_bytes()[..3]);
    let mut body = Vec::new();
    chunk(&mut body, b"VP8X", &x);
    let mut parts: Vec<([u8; 4], Vec<u8>)> = Vec::new();
    if rng.coin(10) {
        parts.push((*b"ICCP", { let n = rng.below(40) as usize; noise(rng, n, 1) }));
    }
    if alpha && !rng.coin(30) {
        parts.push((*b"ALPH", alph(rng, width.max(1), height.max(1))));
    }
    parts.push((*b"VP8 ", frame));
    if exif && !rng.coin(10) {
        parts.push((*b"EXIF", { let n = rng.below(30) as usize; noise(rng, n, 1) }));
    }
    if xmp && !rng.coin(10) {
        parts.push((*b"XMP ", { let n = rng.below(30) as usize; noise(rng, n, 1) }));
    }
    if rng.coin(6) {
        parts.push((*b"ABCD", { let n = rng.below(30) as usize; noise(rng, n, 1) }));
    }
    if rng.coin(8) {
        let i = rng.below(parts.len() as u64) as usize;
        let j = rng.below(parts.len() as u64) as usize;
        parts.swap(i, j);
    }
    let mut last = 0;
    for (name, data) in &parts {
        let before = body.len();
        chunk(&mut body, name, data);
        last = body.len() - before;
    }
    let mut out = riff(&body);
    // Now and then the RIFF size leaves the last chunk out, and up to 19 bytes before it. The crate reads chunks that
    // start up to 10 bytes past the end that the size gives, and no further.
    if rng.coin(12) {
        let short = rng.below(20) as usize;
        let size = (body.len() - last).saturating_sub(short).max(4) as u32 + 4;
        out[4..8].copy_from_slice(&size.to_le_bytes());
    }
    out
}

/// Pixels with smooth gradients, edges and noise.
fn picture(rng: &mut Rng, width: usize, height: usize, per: usize) -> Vec<u8> {
    let kind = rng.below(3);
    let base: Vec<u8> = (0..4).map(|_| rng.below(256) as u8).collect();
    let mut out = Vec::new();
    for y in 0..height {
        for x in 0..width {
            for c in 0..per {
                let v = match kind {
                    0 => (base[c] as usize + x * (c + 1) * 3 + y * 2) as u8,
                    1 => if (x / 7 + y / 5 + c) % 2 == 0 { base[c] } else { 255 - base[c] },
                    _ => rng.below(256) as u8,
                };
                out.push(v);
            }
        }
    }
    out
}

fn from_encoder(rng: &mut Rng) -> Vec<u8> {
    let width = 1 + if rng.coin(6) { rng.below(200) } else { rng.below(70) } as u32;
    let height = 1 + if rng.coin(6) { rng.below(150) } else { rng.below(70) } as u32;
    let (color, per) = [(ColorType::L8, 1), (ColorType::La8, 2), (ColorType::Rgb8, 3), (ColorType::Rgba8, 4)]
        [rng.below(4) as usize];
    let data = picture(rng, width as usize, height as usize, per);
    let mut out = Vec::new();
    let mut e = WebPEncoder::new(&mut out);
    let mut params = EncoderParams::default();
    params.use_lossy = true;
    params.lossy_quality = rng.below(101) as u8;
    e.set_params(params);
    if rng.coin(8) {
        e.set_exif_metadata(vec![1, 2, 3]);
    }
    e.encode(&data, width, height, color).unwrap();
    out
}

fn decode(bytes: &[u8], simple: bool) -> Option<(bool, u32, u32, Vec<u8>)> {
    let mut options = WebPDecodeOptions::default();
    if simple {
        options.lossy_upsampling = UpsamplingMethod::Simple;
    }
    let mut d = WebPDecoder::new_with_options(Cursor::new(bytes), options).ok()?;
    if d.is_animated() {
        return None;
    }
    let mut buf = vec![0u8; d.output_buffer_size()?];
    d.read_image(&mut buf).ok()?;
    let (w, h) = d.dimensions();
    Some((d.has_alpha(), w, h, buf))
}

/// What the crate says of a stream: the kind of container and alpha, or why it refused.
fn why(bytes: &[u8]) -> String {
    let mut d = match WebPDecoder::new(Cursor::new(bytes)) {
        Ok(d) => d,
        Err(e) => return format!("header {e:?}"),
    };
    let alpha = d.has_alpha();
    let Some(n) = d.output_buffer_size() else { return "size".into() };
    let mut buf = vec![0u8; n];
    match d.read_image(&mut buf) {
        Ok(()) => {
            let kind = if bytes.len() > 15 && &bytes[12..16] == b"VP8X" { "extended" } else { "simple" };
            let filter = bytes.windows(9).position(|w| &w[..4] == b"ALPH").map(|i| (bytes[i + 8] >> 2) & 3);
            format!("ok {kind} alpha={alpha} filter={filter:?}")
        }
        Err(e) => {
            let s = format!("{e:?}");
            s[..s.find(|c: char| !c.is_alphanumeric()).unwrap_or(s.len())].to_string()
        }
    }
}

pub fn streams(count: usize, seed: u64) -> Vec<u8> {
    let mut rng = Rng(0x2545f4914f6cdd1d ^ seed.wrapping_mul(0x9e3779b97f4a7c15));
    self_test(&mut rng);
    let mut out = Vec::new();
    for k in 0..count {
        let mut bytes = if k % 4 == 0 { from_encoder(&mut rng) } else { handmade(&mut rng) };
        if k % 6 == 5 && bytes.len() > 21 {
            match rng.below(3) {
                0 => {
                    for _ in 0..1 + rng.below(3) {
                        let at = 12 + rng.below(bytes.len() as u64 - 12) as usize;
                        bytes[at] ^= 1 << rng.below(8);
                    }
                }
                1 => {
                    let n = 12 + rng.below(bytes.len() as u64 - 12) as usize;
                    bytes.truncate(n);
                }
                _ => {
                    let at = 12 + rng.below(bytes.len() as u64 - 12) as usize;
                    bytes[at] = rng.below(256) as u8;
                }
            }
        }
        if std::env::var_os("ORACLE_WHY").is_some() {
            eprintln!("{} {}", if k % 4 == 0 { "encoder" } else { "handmade" }, why(&bytes));
        }
        put(&mut out, &bytes);
        for simple in [false, true] {
            match decode(&bytes, simple) {
                Some((alpha, w, h, buf)) => {
                    out.push(1);
                    out.push(alpha as u8);
                    out.extend_from_slice(&w.to_le_bytes());
                    out.extend_from_slice(&h.to_le_bytes());
                    put(&mut out, &buf);
                }
                None => out.push(0),
            }
        }
    }
    out
}

/// Prints the small lossy file with alpha of the example, and the sum of what the crate decodes from it.
pub fn example() {
    let (width, height) = (24u32, 20u32);
    let mut px = Vec::new();
    for y in 0..height {
        for x in 0..width {
            px.extend_from_slice(&[(x * 10) as u8, (y * 12) as u8, 160, (255 - x * 8) as u8]);
        }
    }
    let mut out = Vec::new();
    let mut e = WebPEncoder::new(&mut out);
    let mut params = EncoderParams::default();
    params.use_lossy = true;
    params.lossy_quality = 60;
    e.set_params(params);
    e.encode(&px, width, height, ColorType::Rgba8).unwrap();
    let (alpha, w, h, buf) = decode(&out, false).unwrap();
    let sum: u64 = buf.iter().map(|&b| b as u64).sum();
    println!("{} bytes, {w} x {h}, alpha {alpha}, sum {sum}, first pixel {:?}", out.len(), &buf[..4]);
    for line in out.chunks(24) {
        println!("    {}", line.iter().map(|b| format!("{b}")).collect::<Vec<_>>().join(", ") + ",");
    }
}
