// Copyright 2026 The image-webp-rattle Authors
// SPDX-License-Identifier: GPL-3.0-only

// The benchmark of bench/src with the crate `image-webp` 0.2.5. With paths, also writes there its lossless stream and
// two lossy streams of quality 80, without and with alpha, and times reading the lossy ones.
use image_webp::{ColorType, EncoderParams, UpsamplingMethod, WebPDecodeOptions, WebPDecoder, WebPEncoder};
use std::hint::black_box;
use std::io::Cursor;
use std::time::Instant;

const SIDE: u32 = 512;
const RUNS: usize = 15;

// Smooth gradients with a little noise, like a photograph.
fn image() -> Vec<u8> {
    let mut state: u32 = 20261223;
    let mut out = Vec::with_capacity((SIDE * SIDE * 4) as usize);
    for y in 0..SIDE {
        for x in 0..SIDE {
            state = state.wrapping_mul(1103515245).wrapping_add(12345);
            let noise = (state >> 16) % 8;
            out.push(((x + noise) / 2) as u8);
            out.push(((y + noise) / 2) as u8);
            out.push(((x + y) / 4) as u8);
            out.push(255);
        }
    }
    out
}

fn report(name: &str, best: u64) {
    println!("{:<28} {:>8} µs", name, best / 1000);
}

fn read(bytes: &[u8], want: &[u8]) -> u64 {
    let mut best = u64::MAX;
    for _ in 0..RUNS {
        let start = Instant::now();
        let mut d = WebPDecoder::new(Cursor::new(black_box(bytes))).unwrap();
        let mut buf = vec![0u8; d.output_buffer_size().unwrap()];
        d.read_image(&mut buf).unwrap();
        best = best.min(start.elapsed().as_nanos() as u64);
        assert!(buf == want);
    }
    best
}

fn main() {
    let pixels = image();
    let mut bytes = Vec::new();
    let mut best = u64::MAX;
    for _ in 0..RUNS {
        let start = Instant::now();
        let mut out = Vec::new();
        WebPEncoder::new(&mut out).encode(black_box(&pixels), SIDE, SIDE, ColorType::Rgba8).unwrap();
        best = best.min(start.elapsed().as_nanos() as u64);
        bytes = out;
    }
    report("write", best);
    println!("{:<28} {:>8}", "bytes written", bytes.len());
    report("read own stream", read(&bytes, &pixels));
    if let Some(path) = std::env::args().nth(1) {
        std::fs::write(path, &bytes).unwrap();
    }
    let rgb: Vec<u8> = pixels.chunks(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
    let rgba: Vec<u8> = pixels.chunks(4).enumerate().flat_map(|(i, p)| [p[0], p[1], p[2], (i % 251) as u8]).collect();
    let mut k = 2;
    for (name, data, color) in [("lossy", &rgb, ColorType::Rgb8), ("lossy with alpha", &rgba, ColorType::Rgba8)] {
        let mut out = Vec::new();
        let mut e = WebPEncoder::new(&mut out);
        let mut params = EncoderParams::default();
        params.use_lossy = true;
        params.lossy_quality = 80;
        e.set_params(params);
        e.encode(data, SIDE, SIDE, color).unwrap();
        for simple in [false, true] {
            report(&format!("read {name}{}", if simple { ", simple" } else { "" }), read_lossy(&out, simple));
        }
        if let Some(path) = std::env::args().nth(k) {
            std::fs::write(path, &out).unwrap();
        }
        k += 1;
    }
}

fn read_lossy(bytes: &[u8], simple: bool) -> u64 {
    let mut best = u64::MAX;
    for _ in 0..RUNS {
        let mut options = WebPDecodeOptions::default();
        if simple {
            options.lossy_upsampling = UpsamplingMethod::Simple;
        }
        let start = Instant::now();
        let mut d = WebPDecoder::new_with_options(Cursor::new(black_box(bytes)), options).unwrap();
        let mut buf = vec![0u8; d.output_buffer_size().unwrap()];
        d.read_image(&mut buf).unwrap();
        best = best.min(start.elapsed().as_nanos() as u64);
        black_box(&buf);
    }
    best
}
