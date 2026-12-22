// Copyright 2026 The image-webp-rattle Authors
// SPDX-License-Identifier: GPL-3.0-only
//! Decodes each stream that the oracle wrote and compares with what `image-webp` 0.2.5 decoded. Then writes images
//! of each layout with this port's encoder, for the oracle to check.
use webp::{ColorType, EncoderParams, UpsamplingMethod, WebPDecodeOptions, WebPDecoder, WebPEncoder};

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

fn put(out: &mut Vec<u8>, data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(data);
}

fn decode(bytes: &[u8]) -> Option<(bool, u32, u32, Vec<u8>)> {
    let mut d = WebPDecoder::new(bytes).ok()?;
    let mut buf = vec![0u8; d.output_buffer_size()?];
    d.read_image(&mut buf).ok()?;
    let (w, h) = d.dimensions();
    Some((d.has_alpha(), w, h, buf))
}

fn decode_with(bytes: &[u8], simple: bool) -> Option<(bool, u32, u32, Vec<u8>)> {
    let mut options = WebPDecodeOptions::new();
    if simple {
        options.lossy_upsampling = UpsamplingMethod::Simple;
    }
    let mut d = WebPDecoder::new_with_options(bytes, options).ok()?;
    let mut buf = vec![0u8; d.output_buffer_size()?];
    d.read_image(&mut buf).ok()?;
    let (w, h) = d.dimensions();
    Some((d.has_alpha(), w, h, buf))
}

fn record(b: &mut &[u8]) -> Option<(bool, u32, u32, Vec<u8>)> {
    let ok = b[0];
    *b = &b[1..];
    if ok == 1 {
        let alpha = b[0] == 1;
        *b = &b[1..];
        let (w, h) = (u32_at(b), u32_at(b));
        Some((alpha, w, h, take(b).to_vec()))
    } else {
        None
    }
}

/// Compares the lossy streams, each with both upsamplings. Returns the streams, those decoded alike, those refused
/// by both and those that differ.
fn lossy(path: &str) -> (u32, u32, u32, u32) {
    let src = std::fs::read(path).unwrap();
    let mut b = src.as_slice();
    let (mut total, mut same, mut refused, mut different) = (0, 0, 0, 0);
    while !b.is_empty() {
        let webp = take(&mut b);
        total += 1;
        let mut k = 0;
        let mut alike = 0;
        let mut both_refuse = 0;
        while k < 2 {
            let want = record(&mut b);
            let got = decode_with(webp, k == 1);
            match (&want, &got) {
                (None, None) => both_refuse += 1,
                (Some(a), Some(g)) if a == g => alike += 1,
                _ => {
                    if different < 5 {
                        eprintln!("lossy stream {}, {} upsampling: image-webp {}, port {}", total - 1,
                            if k == 0 { "bilinear" } else { "simple" },
                            if want.is_some() { "decodes" } else { "refuses" }, if got.is_some() { "decodes" } else { "refuses" });
                    }
                }
            }
            k += 1;
        }
        if alike == 2 {
            same += 1;
        } else if both_refuse == 2 {
            refused += 1;
        } else {
            different += 1;
        }
    }
    (total, same, refused, different)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let src = std::fs::read(&args[1]).unwrap();
    let mut b = src.as_slice();
    let (mut same, mut refused, mut different, mut total) = (0, 0, 0, 0);
    while !b.is_empty() {
        let webp = take(&mut b);
        let ok = b[0];
        b = &b[1..];
        total += 1;
        let want = if ok == 1 {
            let alpha = b[0] == 1;
            b = &b[1..];
            let (w, h) = (u32_at(&mut b), u32_at(&mut b));
            Some((alpha, w, h, take(&mut b).to_vec()))
        } else {
            None
        };
        let got = decode(webp);
        match (&want, &got) {
            (None, None) => refused += 1,
            (Some(a), Some(g)) if a == g => same += 1,
            _ => {
                different += 1;
                if different <= 5 {
                    eprintln!("stream {}: image-webp {}, port {}", total - 1,
                        if want.is_some() { "decodes" } else { "refuses" }, if got.is_some() { "decodes" } else { "refuses" });
                }
            }
        }
    }
    // Images for the encoder: each layout, with and without the predictor, at sizes up to 70 × 40.
    let mut written: Vec<u8> = Vec::new();
    let mut seed: u32 = 11;
    let mut next = || {
        seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
        (seed >> 16) as u8
    };
    let mut count = 0;
    let mut k = 0u32;
    while k < 400 {
        let (color, per, code) = match k % 4 {
            0 => (ColorType::L8, 1usize, 0u8),
            1 => (ColorType::La8, 2, 1),
            2 => (ColorType::Rgb8, 3, 2),
            _ => (ColorType::Rgba8, 4, 3),
        };
        let width = 1 + (next() as u32 % 70);
        let height = 1 + (next() as u32 % 40);
        let flat = next() % 3;
        let mut data: Vec<u8> = Vec::new();
        let mut last = [0u8; 4];
        let mut p = 0;
        while p < width * height {
            if flat == 0 || next() % 4 == 0 {
                last = [next(), next(), next(), next()];
                if flat == 1 {
                    last = [last[0] & 0xf0, last[1] & 0xf0, last[2] & 0xf0, 255];
                }
            }
            data.extend_from_slice(&last[..per]);
            p += 1;
        }
        let mut stream: Vec<u8> = Vec::new();
        let mut e = WebPEncoder::new(&mut stream);
        let mut params = EncoderParams::default();
        params.use_predictor_transform = k % 8 < 4;
        e.set_params(params);
        e.encode(&data, width, height, color).unwrap();
        put(&mut written, &stream);
        written.push(code);
        written.extend_from_slice(&width.to_le_bytes());
        written.extend_from_slice(&height.to_le_bytes());
        put(&mut written, &data);
        count += 1;
        k += 1;
    }
    std::fs::write(&args[2], &written).unwrap();
    println!(
        "{total} lossless streams: {same} decoded as image-webp 0.2.5 decodes them, {refused} refused by both, {different} different; {count} written"
    );
    let mut lossy_different = 0;
    if args.len() > 3 {
        let (n, alike, both, differ) = lossy(&args[3]);
        println!(
            "{n} lossy streams: {alike} decoded as image-webp 0.2.5 decodes them with both upsamplings, {both} refused by both, {differ} different"
        );
        lossy_different = differ;
    }
    if different != 0 || lossy_different != 0 {
        std::process::exit(1);
    }
}
