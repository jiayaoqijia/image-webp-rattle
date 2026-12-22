// Copyright 2026 The image-webp-rattle Authors
// SPDX-License-Identifier: GPL-3.0-only
//! The lossless encoder of `image-webp` 0.2.5: subtract-green, an optional predictor transform that predicts every
//! pixel from the one above, one Huffman code for each channel, and runs of equal pixels as copies at distance 1.

use std::io::Write;

use crate::{ColorType, EncodingError};

const CODE_LENGTH_CODE_ORDER: [usize; 19] = [17, 18, 0, 1, 2, 3, 4, 5, 16, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];

/// Settings of the encoder. Only lossless encoding is supported.
#[derive(Clone, Debug)]
pub struct EncoderParams {
    /// Use a predictor transform. Enabled by default.
    pub use_predictor_transform: bool,
    /// Lossy encoding, which this port refuses.
    pub use_lossy: bool,
    /// The quality of lossy encoding, unused here.
    pub lossy_quality: u8,
}

impl Default for EncoderParams {
    fn default() -> EncoderParams {
        EncoderParams { use_predictor_transform: true, use_lossy: false, lossy_quality: 95 }
    }
}

struct BitWriter {
    out: Vec<u8>,
    buffer: u128,
    nbits: u32,
}

impl BitWriter {
    fn write_bits(&mut self, bits: u64, n: u32) {
        let masked = if n >= 64 { bits } else { bits & ((1u64 << n) - 1) };
        self.buffer |= (masked as u128) << self.nbits;
        self.nbits += n;
        while self.nbits >= 8 {
            self.out.push((self.buffer & 0xff) as u8);
            self.buffer >>= 8;
            self.nbits -= 8;
        }
    }

    fn flush(&mut self) {
        if self.nbits > 0 {
            self.out.push((self.buffer & 0xff) as u8);
            self.buffer = 0;
            self.nbits = 0;
        }
    }
}

/// The prefix code of a run of 5 to 4096 pixels, and its extra bits.
fn length_to_symbol(len: u16) -> (u16, u8) {
    let v = len - 1;
    let mut highest = 0u16;
    while (v >> (highest + 1)) != 0 {
        highest += 1;
    }
    let second = (v >> (highest - 1)) & 1;
    (2 * highest + second, (highest - 1) as u8)
}

fn write_single_entry(w: &mut BitWriter, symbol: u8) {
    w.write_bits(1, 2);
    if symbol <= 1 {
        w.write_bits(0, 1);
        w.write_bits(symbol as u64, 1);
    } else {
        w.write_bits(1, 1);
        w.write_bits(symbol as u64, 8);
    }
}

/// Code lengths of a Huffman code for these frequencies, limited to `limit` bits, and the codes with their bits in
/// the order of the stream. False, with no codes, if fewer than two symbols occur.
fn build_huffman(freq: &[u32], lengths: &mut [u8], codes: &mut [u16], limit: u8) -> bool {
    let n = freq.len();
    let mut i = 0;
    while i < n {
        lengths[i] = 0;
        codes[i] = 0;
        i += 1;
    }
    let mut active: Vec<(u64, usize)> = Vec::new();
    let mut i = 0;
    while i < n {
        if freq[i] > 0 {
            active.push((freq[i] as u64, i));
        }
        i += 1;
    }
    if active.len() <= 1 {
        return false;
    }
    let mut parent = vec![usize::MAX; 2 * n];
    let mut next = n;
    while active.len() > 1 {
        let mut pair = [(0u64, 0usize); 2];
        let mut k = 0;
        while k < 2 {
            let mut best = 0;
            let mut j = 1;
            while j < active.len() {
                if active[j].0 < active[best].0 {
                    best = j;
                }
                j += 1;
            }
            pair[k] = active[best];
            let last = active.len() - 1;
            active[best] = active[last];
            active.truncate(last);
            k += 1;
        }
        parent[pair[0].1] = next;
        parent[pair[1].1] = next;
        active.push((pair[0].0 + pair[1].0, next));
        next += 1;
    }
    let mut max_length = 0u8;
    let mut i = 0;
    while i < n {
        if freq[i] > 0 {
            let mut depth = 0u32;
            let mut node = i;
            while parent[node] != usize::MAX {
                node = parent[node];
                depth += 1;
            }
            let d = if depth > 255 { 255 } else { depth as u8 };
            lengths[i] = d;
            if d > max_length {
                max_length = d;
            }
        }
        i += 1;
    }
    if max_length > limit {
        // As `image-webp` does: count the lengths cut to the limit, move codes down until they fit, and give the
        // longest codes to the rarest symbols.
        let mut counts = [0u32; 16];
        let mut i = 0;
        while i < n {
            let l = if lengths[i] < limit { lengths[i] } else { limit };
            counts[l as usize] += 1;
            i += 1;
        }
        let mut total: u32 = 0;
        let mut l = 1;
        while l <= limit as usize {
            total += counts[l] << (limit as usize - l);
            l += 1;
        }
        while total > 1u32 << limit {
            let mut l = limit as usize - 1;
            while counts[l] == 0 {
                l -= 1;
            }
            counts[l] -= 1;
            counts[limit as usize] -= 1;
            counts[l + 1] += 2;
            total -= 1;
        }
        let mut order: Vec<usize> = Vec::new();
        let mut i = 0;
        while i < n {
            order.push(i);
            i += 1;
        }
        // A stable insertion sort by frequency.
        let mut a = 1;
        while a < n {
            let mut b = a;
            while b > 0 && freq[order[b - 1]] > freq[order[b]] {
                order.swap(b - 1, b);
                b -= 1;
            }
            a += 1;
        }
        let mut len = limit;
        let mut k = 0;
        while k < n {
            let s = order[k];
            if freq[s] > 0 {
                while counts[len as usize] == 0 {
                    len -= 1;
                }
                lengths[s] = len;
                counts[len as usize] -= 1;
            }
            k += 1;
        }
    }
    let mut code = 0u32;
    let mut len = 1u8;
    while len <= limit {
        let mut i = 0;
        while i < n {
            if lengths[i] == len {
                let mut r = 0u16;
                let mut b = 0;
                while b < len {
                    r |= (((code >> (len - 1 - b)) & 1) as u16) << b;
                    b += 1;
                }
                codes[i] = r;
                code += 1;
            }
            i += 1;
        }
        code <<= 1;
        len += 1;
    }
    true
}

fn write_huffman_tree(w: &mut BitWriter, freq: &[u32], lengths: &mut [u8], codes: &mut [u16]) {
    if !build_huffman(freq, lengths, codes, 15) {
        let mut symbol = 0;
        let mut i = 0;
        while i < freq.len() {
            if freq[i] > 0 {
                symbol = i;
                break;
            }
            i += 1;
        }
        write_single_entry(w, symbol as u8);
        return;
    }
    let mut cl_lengths = [0u8; 16];
    let mut cl_codes = [0u16; 16];
    let mut cl_freq = [0u32; 16];
    let mut i = 0;
    while i < lengths.len() {
        cl_freq[lengths[i] as usize] += 1;
        i += 1;
    }
    let single = !build_huffman(&cl_freq, &mut cl_lengths, &mut cl_codes, 7);
    w.write_bits(0, 1);
    w.write_bits(19 - 4, 4);
    let mut k = 0;
    while k < 19 {
        let i = CODE_LENGTH_CODE_ORDER[k];
        if i > 15 || cl_freq[i] == 0 {
            w.write_bits(0, 3);
        } else if single {
            w.write_bits(1, 3);
        } else {
            w.write_bits(cl_lengths[i] as u64, 3);
        }
        k += 1;
    }
    if lengths.len() == 256 {
        w.write_bits(1, 1);
        w.write_bits(3, 3);
        w.write_bits(254, 8);
    } else {
        w.write_bits(0, 1);
    }
    if !single {
        let mut i = 0;
        while i < lengths.len() {
            let l = lengths[i] as usize;
            w.write_bits(cl_codes[l] as u64, cl_lengths[l] as u32);
            i += 1;
        }
    }
}

/// The length of the run of pixels equal to pixel `p` that follow it, at most 4096.
fn run_after(pixels: &[u8], p: usize) -> usize {
    let count = pixels.len() / 4;
    let mut run = 0;
    while run < 4096 && p + 1 + run < count {
        let a = 4 * p;
        let b = 4 * (p + 1 + run);
        if pixels[a..a + 4] != pixels[b..b + 4] {
            break;
        }
        run += 1;
    }
    run
}

fn run_symbol(run: usize) -> (usize, u8, u64) {
    if run <= 4 {
        (256 + run - 1, 0, 0)
    } else {
        let (symbol, extra) = length_to_symbol(run as u16);
        (256 + symbol as usize, extra, (run as u64 - 1) & ((1u64 << extra) - 1))
    }
}

/// The VP8L bitstream of an image.
fn encode_frame(data: &[u8], width: u32, height: u32, color: ColorType, params: &EncoderParams) -> Result<Vec<u8>, EncodingError> {
    let (is_color, is_alpha, per) = match color {
        ColorType::L8 => (false, false, 1u64),
        ColorType::La8 => (false, true, 2),
        ColorType::Rgb8 => (true, false, 3),
        ColorType::Rgba8 => (true, true, 4),
    };
    if width as u64 * height as u64 * per != data.len() as u64 {
        return Err(EncodingError::InvalidDimensions);
    }
    if width == 0 || width > 16384 || height == 0 || height > 16384 {
        return Err(EncodingError::InvalidDimensions);
    }
    let w = &mut BitWriter { out: Vec::new(), buffer: 0, nbits: 0 };
    w.write_bits(0x2f, 8);
    w.write_bits(width as u64 - 1, 14);
    w.write_bits(height as u64 - 1, 14);
    w.write_bits(is_alpha as u64, 1);
    w.write_bits(0, 3);
    // Subtract green.
    w.write_bits(0b101, 3);
    if params.use_predictor_transform {
        // A predictor transform with blocks of 2^9 pixels, all of mode 2: the pixel above.
        w.write_bits(0b111001, 6);
        w.write_bits(0, 1);
        write_single_entry(w, 2);
        let mut k = 0;
        while k < 4 {
            write_single_entry(w, 0);
            k += 1;
        }
    }
    w.write_bits(0, 1);
    w.write_bits(0, 1);
    w.write_bits(0, 1);
    let count = width as usize * height as usize;
    let mut pixels: Vec<u8> = Vec::new();
    let mut p = 0;
    while p < count {
        match color {
            ColorType::L8 => {
                let v = data[p];
                pixels.push(v);
                pixels.push(v);
                pixels.push(v);
                pixels.push(255);
            }
            ColorType::La8 => {
                let v = data[2 * p];
                pixels.push(v);
                pixels.push(v);
                pixels.push(v);
                pixels.push(data[2 * p + 1]);
            }
            ColorType::Rgb8 => {
                pixels.push(data[3 * p]);
                pixels.push(data[3 * p + 1]);
                pixels.push(data[3 * p + 2]);
                pixels.push(255);
            }
            ColorType::Rgba8 => {
                pixels.push(data[4 * p]);
                pixels.push(data[4 * p + 1]);
                pixels.push(data[4 * p + 2]);
                pixels.push(data[4 * p + 3]);
            }
        }
        p += 1;
    }
    let mut p = 0;
    while p < count {
        let g = pixels[4 * p + 1];
        pixels[4 * p] = pixels[4 * p].wrapping_sub(g);
        pixels[4 * p + 2] = pixels[4 * p + 2].wrapping_sub(g);
        p += 1;
    }
    if params.use_predictor_transform {
        let row = width as usize * 4;
        let mut y = height as usize - 1;
        while y >= 1 {
            let mut i = 0;
            while i < row {
                pixels[y * row + i] = pixels[y * row + i].wrapping_sub(pixels[(y - 1) * row + i]);
                i += 1;
            }
            y -= 1;
        }
        let mut i = row;
        while i > 4 {
            i -= 1;
            pixels[i] = pixels[i].wrapping_sub(pixels[i - 4]);
        }
        pixels[3] = pixels[3].wrapping_sub(255);
    }
    let mut f0 = [0u32; 256];
    let mut f1 = [0u32; 280];
    let mut f2 = [0u32; 256];
    let mut f3 = [0u32; 256];
    match color {
        ColorType::L8 => {
            f0[0] = 1;
            f2[0] = 1;
            f3[0] = 1;
        }
        ColorType::La8 => {
            f0[0] = 1;
            f2[0] = 1;
        }
        ColorType::Rgb8 => {
            f3[0] = 1;
        }
        ColorType::Rgba8 => {}
    }
    let mut p = 0;
    while p < count {
        f1[pixels[4 * p + 1] as usize] += 1;
        if is_color {
            f0[pixels[4 * p] as usize] += 1;
            f2[pixels[4 * p + 2] as usize] += 1;
        }
        if is_alpha {
            f3[pixels[4 * p + 3] as usize] += 1;
        }
        let run = run_after(&pixels, p);
        if run > 0 {
            f1[run_symbol(run).0] += 1;
        }
        p += 1 + run;
    }
    let mut l0 = [0u8; 256];
    let mut l1 = [0u8; 280];
    let mut l2 = [0u8; 256];
    let mut l3 = [0u8; 256];
    let mut c0 = [0u16; 256];
    let mut c1 = [0u16; 280];
    let mut c2 = [0u16; 256];
    let mut c3 = [0u16; 256];
    write_huffman_tree(w, &f1, &mut l1, &mut c1);
    if is_color {
        write_huffman_tree(w, &f0, &mut l0, &mut c0);
        write_huffman_tree(w, &f2, &mut l2, &mut c2);
    } else {
        write_single_entry(w, 0);
        write_single_entry(w, 0);
    }
    if is_alpha {
        write_huffman_tree(w, &f3, &mut l3, &mut c3);
    } else if params.use_predictor_transform {
        write_single_entry(w, 0);
    } else {
        write_single_entry(w, 255);
    }
    write_single_entry(w, 1);
    let mut p = 0;
    while p < count {
        let g = pixels[4 * p + 1] as usize;
        w.write_bits(c1[g] as u64, l1[g] as u32);
        if is_color {
            let r = pixels[4 * p] as usize;
            let b = pixels[4 * p + 2] as usize;
            w.write_bits(c0[r] as u64, l0[r] as u32);
            w.write_bits(c2[b] as u64, l2[b] as u32);
        }
        if is_alpha {
            let a = pixels[4 * p + 3] as usize;
            w.write_bits(c3[a] as u64, l3[a] as u32);
        }
        let run = run_after(&pixels, p);
        if run > 0 {
            let (symbol, extra, bits) = run_symbol(run);
            w.write_bits(c1[symbol] as u64, l1[symbol] as u32);
            w.write_bits(bits, extra as u32);
        }
        p += 1 + run;
    }
    w.flush();
    Ok(std::mem::take(&mut w.out))
}

/// A WebP encoder that writes the simple lossless format.
pub struct WebPEncoder<W: Write> {
    writer: W,
    params: EncoderParams,
}

impl<W: Write> WebPEncoder<W> {
    pub fn new(w: W) -> WebPEncoder<W> {
        WebPEncoder { writer: w, params: EncoderParams::default() }
    }

    pub fn set_params(&mut self, params: EncoderParams) {
        self.params = params;
    }

    /// Encodes `data`, `width` by `height` pixels of the given layout, and writes the stream.
    pub fn encode(mut self, data: &[u8], width: u32, height: u32, color: ColorType) -> Result<(), EncodingError> {
        if self.params.use_lossy {
            return Err(EncodingError::Unsupported);
        }
        let frame = encode_frame(data, width, height, color, &self.params)?;
        let padded = frame.len() + frame.len() % 2;
        self.writer.write_all(b"RIFF")?;
        self.writer.write_all(&((padded + 8 + 4) as u32).to_le_bytes())?;
        self.writer.write_all(b"WEBP")?;
        self.writer.write_all(b"VP8L")?;
        self.writer.write_all(&(frame.len() as u32).to_le_bytes())?;
        self.writer.write_all(&frame)?;
        if frame.len() % 2 == 1 {
            self.writer.write_all(&[0])?;
        }
        Ok(())
    }
}
