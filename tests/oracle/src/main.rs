// Copyright 2026 The image-webp-rattle Authors
// SPDX-License-Identifier: GPL-3.0-only
//! Writes lossless WebP streams and what `image-webp` 0.2.5 decodes from each. Some come from the crate's own
//! encoder. The others come from a random VP8L writer here, which uses all four transforms in random orders, every
//! predictor mode, color caches, several Huffman groups, simple and normal codes with run-length coded lengths, and
//! backward copies at plane codes and plain distances. A fifth of the streams are damaged. With `check`, reads the
//! streams that the port wrote and checks that the crate decodes from them the pixels that the port meant.
use image_webp::{ColorType, EncoderParams, WebPDecoder, WebPEncoder};
use std::io::{Cursor, Read, Write};

mod lossy;

pub(crate) struct Rng(pub(crate) u64);
impl Rng {
    pub(crate) fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    pub(crate) fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    pub(crate) fn coin(&mut self, k: u64) -> bool {
        self.below(k) == 0
    }
}

struct BitW {
    out: Vec<u8>,
    buf: u128,
    n: u32,
}
impl BitW {
    fn new() -> BitW {
        BitW { out: Vec::new(), buf: 0, n: 0 }
    }
    fn w(&mut self, bits: u64, n: u32) {
        let bits = if n >= 64 { bits } else { bits & ((1u64 << n) - 1) };
        self.buf |= (bits as u128) << self.n;
        self.n += n;
        while self.n >= 8 {
            self.out.push(self.buf as u8);
            self.buf >>= 8;
            self.n -= 8;
        }
    }
    fn finish(mut self) -> Vec<u8> {
        if self.n > 0 {
            self.out.push(self.buf as u8);
        }
        self.out
    }
}

const ORDER: [usize; 19] = [17, 18, 0, 1, 2, 3, 4, 5, 16, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
const MAP: [(i32, i32); 120] = [
    (0, 1), (1, 0), (1, 1), (-1, 1), (0, 2), (2, 0), (1, 2), (-1, 2), (2, 1), (-2, 1), (2, 2), (-2, 2), (0, 3),
    (3, 0), (1, 3), (-1, 3), (3, 1), (-3, 1), (2, 3), (-2, 3), (3, 2), (-3, 2), (0, 4), (4, 0), (1, 4), (-1, 4),
    (4, 1), (-4, 1), (3, 3), (-3, 3), (2, 4), (-2, 4), (4, 2), (-4, 2), (0, 5), (3, 4), (-3, 4), (4, 3), (-4, 3),
    (5, 0), (1, 5), (-1, 5), (5, 1), (-5, 1), (2, 5), (-2, 5), (5, 2), (-5, 2), (4, 4), (-4, 4), (3, 5), (-3, 5),
    (5, 3), (-5, 3), (0, 6), (6, 0), (1, 6), (-1, 6), (6, 1), (-6, 1), (2, 6), (-2, 6), (6, 2), (-6, 2), (4, 5),
    (-4, 5), (5, 4), (-5, 4), (3, 6), (-3, 6), (6, 3), (-6, 3), (0, 7), (7, 0), (1, 7), (-1, 7), (5, 5), (-5, 5),
    (7, 1), (-7, 1), (4, 6), (-4, 6), (6, 4), (-6, 4), (2, 7), (-2, 7), (7, 2), (-7, 2), (3, 7), (-3, 7), (7, 3),
    (-7, 3), (5, 6), (-5, 6), (6, 5), (-6, 5), (8, 0), (4, 7), (-4, 7), (7, 4), (-7, 4), (8, 1), (8, 2), (6, 6),
    (-6, 6), (8, 3), (5, 7), (-5, 7), (7, 5), (-7, 5), (8, 4), (6, 7), (-6, 7), (7, 6), (-7, 6), (8, 5), (7, 7),
    (-7, 7), (8, 6), (8, 7),
];

/// Huffman code lengths for the symbols that occur, at most `limit` bits, by repeatedly joining the two rarest.
fn huff_lengths(freq: &[u32], limit: u8) -> Vec<u8> {
    let n = freq.len();
    let mut lengths = vec![0u8; n];
    let mut active: Vec<(u64, usize)> = (0..n).filter(|&i| freq[i] > 0).map(|i| (freq[i] as u64, i)).collect();
    if active.len() == 1 {
        lengths[active[0].1] = 1;
        return lengths;
    }
    let mut parent = vec![usize::MAX; 2 * n];
    let mut next = n;
    while active.len() > 1 {
        active.sort();
        let a = active.remove(0);
        let b = active.remove(0);
        parent[a.1] = next;
        parent[b.1] = next;
        active.push((a.0 + b.0, next));
        next += 1;
    }
    for i in 0..n {
        if freq[i] > 0 {
            let (mut d, mut v) = (0u8, i);
            while parent[v] != usize::MAX {
                v = parent[v];
                d += 1;
            }
            lengths[i] = d;
        }
    }
    // Cut to the limit, then lengthen the shortest codes until the code fits.
    if lengths.iter().any(|&l| l > limit) {
        let mut counts = [0u32; 16];
        for &l in &lengths {
            if l > 0 {
                counts[l.min(limit) as usize] += 1;
            }
        }
        let mut total: u32 = (1..=limit as usize).map(|l| counts[l] << (limit as usize - l)).sum();
        while total > 1 << limit {
            let mut l = limit as usize - 1;
            while counts[l] == 0 {
                l -= 1;
            }
            counts[l] -= 1;
            counts[limit as usize] -= 1;
            counts[l + 1] += 2;
            total -= 1;
        }
        let mut idx: Vec<usize> = (0..n).filter(|&i| freq[i] > 0).collect();
        idx.sort_by_key(|&i| freq[i]);
        let mut len = limit;
        for i in idx {
            while counts[len as usize] == 0 {
                len -= 1;
            }
            lengths[i] = len;
            counts[len as usize] -= 1;
        }
    }
    lengths
}

/// Codes for these lengths, with their bits in the order of the stream.
fn canon(lengths: &[u8]) -> Vec<u16> {
    let mut codes = vec![0u16; lengths.len()];
    let mut code = 0u32;
    for len in 1..=15u8 {
        for (i, &l) in lengths.iter().enumerate() {
            if l == len {
                let mut r = 0u16;
                for b in 0..len {
                    r |= (((code >> (len - 1 - b)) & 1) as u16) << b;
                }
                codes[i] = r;
                code += 1;
            }
        }
        code <<= 1;
    }
    codes
}

enum Code {
    One(u16),
    Two(u16, u16),
    Normal(Vec<u8>, Vec<u16>),
}

fn make_code(rng: &mut Rng, freq: &[u32]) -> Code {
    let used: Vec<usize> = (0..freq.len()).filter(|&i| freq[i] > 0).collect();
    if used.is_empty() {
        return Code::One(0);
    }
    if used.len() == 1 && used[0] < 256 && !rng.coin(4) {
        return Code::One(used[0] as u16);
    }
    if used.len() == 2 && used[1] < 256 && rng.coin(2) {
        return if rng.coin(2) { Code::Two(used[0] as u16, used[1] as u16) } else { Code::Two(used[1] as u16, used[0] as u16) };
    }
    let lengths = huff_lengths(freq, 15);
    let codes = canon(&lengths);
    Code::Normal(lengths, codes)
}

fn write_symbol_8(w: &mut BitW, rng: &mut Rng, s: u16) {
    if s < 2 && rng.coin(2) {
        w.w(0, 1);
        w.w(s as u64, 1);
    } else {
        w.w(1, 1);
        w.w(s as u64, 8);
    }
}

fn write_code(w: &mut BitW, rng: &mut Rng, code: &Code) {
    match code {
        Code::One(s) => {
            w.w(1, 1);
            w.w(0, 1);
            write_symbol_8(w, rng, *s);
        }
        Code::Two(a, b) => {
            w.w(1, 1);
            w.w(1, 1);
            write_symbol_8(w, rng, *a);
            w.w(*b as u64, 8);
        }
        Code::Normal(lengths, _) => {
            w.w(0, 1);
            // Tokens of the code-length code: a length, 16 to repeat the last nonzero one, 17 and 18 for zeros.
            let mut tokens: Vec<(usize, u64, u32)> = Vec::new();
            let mut i = 0;
            let mut prev = 0u8;
            while i < lengths.len() {
                let l = lengths[i];
                let mut run = 1;
                while i + run < lengths.len() && lengths[i + run] == l {
                    run += 1;
                }
                if l == 0 && run >= 3 && rng.coin(2) {
                    let r = run.min(138);
                    if r >= 11 {
                        tokens.push((18, (r - 11) as u64, 7));
                    } else {
                        tokens.push((17, (r - 3) as u64, 3));
                    }
                    i += r;
                } else if l != 0 && l == prev && run >= 3 && rng.coin(2) {
                    let r = run.min(6);
                    tokens.push((16, (r - 3) as u64, 2));
                    i += r;
                } else {
                    tokens.push((l as usize, 0, 0));
                    if l != 0 {
                        prev = l;
                    }
                    i += 1;
                }
            }
            // Leave out trailing zero lengths and say how many tokens there are.
            let mut count = tokens.len();
            let mut cut = false;
            if rng.coin(2) {
                while count > 2 && tokens[count - 1].0 == 0 {
                    count -= 1;
                    cut = true;
                }
            }
            let mut f = [0u32; 19];
            for t in &tokens[..count] {
                f[t.0] += 1;
            }
            let cl = huff_lengths(&f, 7);
            let clc = canon(&cl);
            let last = (0..19).rev().find(|&k| cl[ORDER[k]] != 0).unwrap_or(0);
            let n = (last + 1).max(4);
            w.w((n - 4) as u64, 4);
            for k in 0..n {
                w.w(cl[ORDER[k]] as u64, 3);
            }
            if cut || rng.coin(4) {
                let m = (count - 2) as u64;
                let mut k = 0;
                while m >= 1 << (2 + 2 * k) {
                    k += 1;
                }
                w.w(1, 1);
                w.w(k as u64, 3);
                w.w(m, 2 + 2 * k as u32);
            } else {
                w.w(0, 1);
            }
            let single = f.iter().filter(|&&x| x > 0).count() == 1;
            for t in &tokens[..count] {
                if !single {
                    w.w(clc[t.0] as u64, cl[t.0] as u32);
                }
                w.w(t.1, t.2);
            }
        }
    }
}

fn write_sym(w: &mut BitW, code: &Code, s: usize) {
    match code {
        Code::One(_) => {}
        Code::Two(_, b) => w.w((s == *b as usize) as u64, 1),
        // A code with one symbol takes no bits.
        Code::Normal(lengths, codes) => {
            if lengths.iter().filter(|&&l| l > 0).count() > 1 {
                w.w(codes[s] as u64, lengths[s] as u32)
            }
        }
    }
}

/// A prefix code for a value of 1 or more: its symbol, extra bits and their count.
fn prefix(v: usize) -> (usize, u64, u32) {
    if v <= 4 {
        return (v - 1, 0, 0);
    }
    let n = v - 1;
    let h = 63 - (n as u64).leading_zeros();
    let second = (n >> (h - 1)) & 1;
    (2 * h as usize + second, (n & ((1 << (h - 1)) - 1)) as u64, h - 1)
}

fn cache_slot(p: [u8; 4], bits: u32) -> usize {
    let word = (p[3] as u32) << 24 | (p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32;
    (0x1e35a7bdu32.wrapping_mul(word) >> (32 - bits)) as usize
}

fn subsample(n: usize, bits: u32) -> usize {
    (n + (1 << bits) - 1) >> bits
}

enum Token {
    Literal([u8; 4]),
    Copy(usize, usize),
    Cache(usize),
}

/// One entropy-coded image of `xs` by `ys` pixels, red, green, blue, alpha. `argb` allows Huffman groups.
fn write_image(w: &mut BitW, rng: &mut Rng, px: &[[u8; 4]], xs: usize, ys: usize, argb: bool) {
    let cache_bits = if rng.coin(3) { 1 + rng.below(11) as u32 } else { 0 };
    if cache_bits > 0 {
        w.w(1, 1);
        w.w(cache_bits as u64, 4);
    } else {
        w.w(0, 1);
    }
    let mut hbits = 0u32;
    let mut hx = 1;
    let mut groups_image: Vec<usize> = Vec::new();
    let mut groups = 1;
    if argb {
        if rng.coin(3) {
            hbits = 2 + rng.below(8) as u32;
            hx = subsample(xs, hbits);
            let hy = subsample(ys, hbits);
            let g = 1 + rng.below(3) as usize;
            groups_image = (0..hx * hy).map(|_| rng.below(g as u64) as usize).collect();
            groups = groups_image.iter().max().unwrap() + 1;
            let sub: Vec<[u8; 4]> =
                groups_image.iter().map(|&k| [(k >> 8) as u8, k as u8, rng.below(256) as u8, rng.below(256) as u8]).collect();
            w.w(1, 1);
            w.w((hbits - 2) as u64, 3);
            write_image(w, rng, &sub, hx, hy, false);
        } else {
            w.w(0, 1);
        }
    }
    let group_of = |i: usize| -> usize {
        if hbits == 0 {
            0
        } else {
            let (x, y) = (i % xs, i / xs);
            groups_image[(y >> hbits) * hx + (x >> hbits)]
        }
    };
    // Tokens, with the color cache kept as the decoder keeps it.
    let mut cache = vec![[0u8; 4]; if cache_bits > 0 { 1 << cache_bits } else { 0 }];
    let mut tokens: Vec<(usize, Token)> = Vec::new();
    let total = xs * ys;
    let mut i = 0;
    while i < total {
        let p = px[i];
        let g = group_of(i);
        if cache_bits > 0 && cache[cache_slot(p, cache_bits)] == p && rng.coin(2) {
            tokens.push((g, Token::Cache(cache_slot(p, cache_bits))));
            i += 1;
            continue;
        }
        if i > 0 && rng.coin(2) {
            // A copy: a plane code or a plain distance, as long as the pixels match.
            let (code, dist) = if rng.coin(3) {
                let d = 1 + rng.below(i.min(300) as u64) as usize;
                (d + 120, d)
            } else {
                let c = 1 + rng.below(120) as usize;
                let (dx, dy) = MAP[c - 1];
                let d = (dx + dy * xs as i32).max(1) as usize;
                (c, d)
            };
            if dist <= i {
                let mut len = 0;
                while i + len < total && len < 4096 && px[i + len] == px[i + len - dist] {
                    len += 1;
                }
                if len > 0 {
                    let len = 1 + rng.below(len as u64) as usize;
                    if dist != 1 && cache_bits > 0 {
                        for k in 0..len {
                            cache[cache_slot(px[i + k], cache_bits)] = px[i + k];
                        }
                    }
                    tokens.push((g, Token::Copy(len, code)));
                    i += len;
                    continue;
                }
            }
        }
        if cache_bits > 0 {
            cache[cache_slot(p, cache_bits)] = p;
        }
        tokens.push((g, Token::Literal(p)));
        i += 1;
    }
    let gsize = 280 + if cache_bits > 0 { 1 << cache_bits } else { 0 };
    let mut freq: Vec<[Vec<u32>; 5]> =
        (0..groups).map(|_| [vec![0; gsize], vec![0; 256], vec![0; 256], vec![0; 256], vec![0; 40]]).collect();
    for (g, t) in &tokens {
        let f = &mut freq[*g];
        match t {
            Token::Literal(p) => {
                f[0][p[1] as usize] += 1;
                f[1][p[0] as usize] += 1;
                f[2][p[2] as usize] += 1;
                f[3][p[3] as usize] += 1;
            }
            Token::Copy(len, code) => {
                f[0][256 + prefix(*len).0] += 1;
                f[4][prefix(*code).0] += 1;
            }
            Token::Cache(k) => f[0][280 + k] += 1,
        }
    }
    let codes: Vec<Vec<Code>> = freq.iter().map(|f| f.iter().map(|x| make_code(rng, x)).collect()).collect();
    for group in &codes {
        for c in group {
            write_code(w, rng, c);
        }
    }
    for (g, t) in &tokens {
        let c = &codes[*g];
        match t {
            Token::Literal(p) => {
                write_sym(w, &c[0], p[1] as usize);
                write_sym(w, &c[1], p[0] as usize);
                write_sym(w, &c[2], p[2] as usize);
                write_sym(w, &c[3], p[3] as usize);
            }
            Token::Copy(len, code) => {
                let (s, bits, n) = prefix(*len);
                write_sym(w, &c[0], 256 + s);
                w.w(bits, n);
                let (s, bits, n) = prefix(*code);
                write_sym(w, &c[4], s);
                w.w(bits, n);
            }
            Token::Cache(k) => write_sym(w, &c[0], 280 + k),
        }
    }
}

fn riff(vp8l: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&((vp8l.len() + vp8l.len() % 2 + 12) as u32).to_le_bytes());
    out.extend_from_slice(b"WEBP");
    out.extend_from_slice(b"VP8L");
    out.extend_from_slice(&(vp8l.len() as u32).to_le_bytes());
    out.extend_from_slice(vp8l);
    if vp8l.len() % 2 == 1 {
        out.push(0);
    }
    out
}

/// Pixels with runs and repeats, from a few colors or from noise.
pub(crate) fn content(rng: &mut Rng, n: usize) -> Vec<[u8; 4]> {
    let few = rng.coin(2);
    let palette: Vec<[u8; 4]> = (0..1 + rng.below(6)).map(|_| [0u8; 4].map(|_| rng.below(256) as u8)).collect();
    let mut out = Vec::new();
    while out.len() < n {
        let p = if few { palette[rng.below(palette.len() as u64) as usize] } else { [0u8; 4].map(|_| rng.below(256) as u8) };
        let run = if rng.coin(3) { 1 + rng.below(12) as usize } else { 1 };
        for _ in 0..run.min(n - out.len()) {
            out.push(p);
        }
    }
    out
}

fn handmade(rng: &mut Rng) -> Vec<u8> {
    let width = 1 + if rng.coin(4) { rng.below(64) } else { rng.below(12) } as usize;
    let height = 1 + if rng.coin(4) { rng.below(48) } else { rng.below(10) } as usize;
    let mut w = BitW::new();
    w.w(0x2f, 8);
    w.w(width as u64 - 1, 14);
    w.w(height as u64 - 1, 14);
    w.w(rng.below(2), 1);
    w.w(0, 3);
    let mut xs = width;
    let mut kinds = vec![0u64, 1, 2, 3];
    let count = rng.below(5) as usize;
    for k in 0..count {
        let j = k + rng.below((4 - k) as u64) as usize;
        kinds.swap(k, j);
        let kind = kinds[k];
        w.w(1, 1);
        w.w(kind, 2);
        match kind {
            0 | 1 => {
                let bits = 2 + rng.below(8) as u32;
                w.w((bits - 2) as u64, 3);
                let (bx, by) = (subsample(xs, bits), subsample(height, bits));
                let sub: Vec<[u8; 4]> = (0..bx * by)
                    .map(|_| {
                        let mut p = [0u8; 4].map(|_| rng.below(256) as u8);
                        if kind == 0 {
                            p[1] = rng.below(16) as u8;
                        }
                        p
                    })
                    .collect();
                write_image(&mut w, rng, &sub, bx, by, false);
            }
            2 => {}
            _ => {
                let size = if rng.coin(2) { 1 + rng.below(16) } else { 1 + rng.below(256) } as usize;
                w.w(size as u64 - 1, 8);
                let sub: Vec<[u8; 4]> = (0..size).map(|_| [0u8; 4].map(|_| rng.below(256) as u8)).collect();
                write_image(&mut w, rng, &sub, size, 1, false);
                let pb = if size <= 2 { 3 } else if size <= 4 { 2 } else if size <= 16 { 1 } else { 0 };
                xs = subsample(xs, pb);
            }
        }
    }
    w.w(0, 1);
    let px = content(rng, xs * height);
    write_image(&mut w, rng, &px, xs, height, true);
    riff(&w.finish())
}

fn from_encoder(rng: &mut Rng) -> Vec<u8> {
    let width = 1 + rng.below(40) as u32;
    let height = 1 + rng.below(40) as u32;
    let (color, per) = [(ColorType::L8, 1), (ColorType::La8, 2), (ColorType::Rgb8, 3), (ColorType::Rgba8, 4)]
        [rng.below(4) as usize];
    let px = content(rng, (width * height) as usize);
    let data: Vec<u8> = px.iter().flat_map(|p| p[..per].to_vec()).collect();
    let mut out = Vec::new();
    let mut e = WebPEncoder::new(&mut out);
    let mut params = EncoderParams::default();
    params.use_predictor_transform = rng.coin(2);
    e.set_params(params);
    e.encode(&data, width, height, color).unwrap();
    out
}

fn why(bytes: &[u8]) -> String {
    let mut d = match WebPDecoder::new(Cursor::new(bytes)) {
        Ok(d) => d,
        Err(e) => return format!("header {e:?}"),
    };
    let mut buf = vec![0u8; d.output_buffer_size().unwrap()];
    match d.read_image(&mut buf) {
        Ok(()) => "ok".into(),
        Err(e) => format!("{e:?}"),
    }
}

fn decode(bytes: &[u8]) -> Option<(bool, u32, u32, Vec<u8>)> {
    let mut d = WebPDecoder::new(Cursor::new(bytes)).ok()?;
    let mut buf = vec![0u8; d.output_buffer_size()?];
    d.read_image(&mut buf).ok()?;
    let (w, h) = d.dimensions();
    Some((d.has_alpha(), w, h, buf))
}

pub(crate) fn put(out: &mut Vec<u8>, data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(data);
}

fn take<'a>(b: &mut &'a [u8]) -> &'a [u8] {
    let n = u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize;
    let d = &b[4..4 + n];
    *b = &b[4 + n..];
    d
}

fn u32_at(b: &mut &[u8]) -> u32 {
    let v = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    *b = &b[4..];
    v
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("example") {
        lossy::example();
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("lossy") {
        let count = std::env::args().nth(2).map(|n| n.parse().unwrap()).unwrap_or(4000);
        let seed = std::env::args().nth(3).map(|n| n.parse().unwrap()).unwrap_or(0);
        std::io::stdout().write_all(&lossy::streams(count, seed)).unwrap();
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("check") {
        let mut input = Vec::new();
        std::io::stdin().read_to_end(&mut input).unwrap();
        let mut b = input.as_slice();
        let (mut n, mut bad) = (0, 0);
        while !b.is_empty() {
            let webp = take(&mut b);
            let color = b[0];
            b = &b[1..];
            let (w, h) = (u32_at(&mut b), u32_at(&mut b));
            let data = take(&mut b);
            n += 1;
            let alpha = color == 1 || color == 3;
            let want: Vec<u8> = (0..(w * h) as usize)
                .flat_map(|p| {
                    let px = match color {
                        0 => [data[p], data[p], data[p], 255],
                        1 => [data[2 * p], data[2 * p], data[2 * p], data[2 * p + 1]],
                        2 => [data[3 * p], data[3 * p + 1], data[3 * p + 2], 255],
                        _ => [data[4 * p], data[4 * p + 1], data[4 * p + 2], data[4 * p + 3]],
                    };
                    px[..if alpha { 4 } else { 3 }].to_vec()
                })
                .collect();
            match decode(webp) {
                Some((a, dw, dh, buf)) if a == alpha && dw == w && dh == h && buf == want => {}
                _ => bad += 1,
            }
        }
        println!("image-webp 0.2.5 read {n} streams that the port wrote: {} the same, {bad} different", n - bad);
        std::process::exit(if bad == 0 { 0 } else { 1 });
    }
    let mut rng = Rng(0x9e3779b97f4a7c15);
    let mut out = Vec::new();
    for k in 0..3000 {
        let mut bytes = if k % 4 == 0 { from_encoder(&mut rng) } else { handmade(&mut rng) };
        if k % 5 == 4 {
            match rng.below(3) {
                0 => {
                    let at = 20 + rng.below(bytes.len() as u64 - 20) as usize;
                    bytes[at] ^= 1 << rng.below(8);
                }
                1 => {
                    let n = 20 + rng.below(bytes.len() as u64 - 20) as usize;
                    bytes.truncate(n);
                }
                _ => {
                    let at = 21 + rng.below((bytes.len() as u64 - 21).max(1)) as usize;
                    if at < bytes.len() {
                        bytes[at] = rng.below(256) as u8;
                    }
                }
            }
        }
        if std::env::var_os("ORACLE_WHY").is_some() {
            eprintln!("{} {} {}", k % 4 == 0, k % 5 == 4, why(&bytes));
        }
        put(&mut out, &bytes);
        match decode(&bytes) {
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
    std::io::stdout().write_all(&out).unwrap();
}
