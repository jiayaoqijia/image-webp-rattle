// Copyright 2026 The image-webp-rattle Authors
// SPDX-License-Identifier: GPL-3.0-only

// Writes and reads a 512 × 512 RGBA image, and reads the streams that `image-webp` wrote of it (the paths given,
// which bench/rust writes): lossless, then lossy without and with alpha. bench/rust times the same work with the
// crate.
use std::hint::black_box;
use std::time::Instant;
use webp::{ColorType, UpsamplingMethod, WebPDecodeOptions, WebPDecoder, WebPEncoder};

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
        let mut d = WebPDecoder::new(black_box(bytes)).unwrap();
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
        let theirs = std::fs::read(path).unwrap();
        report("read stream of image-webp", read(&theirs, &pixels));
    }
    let mut k = 2;
    while k < 4 {
        if let Some(path) = std::env::args().nth(k) {
            let lossy = std::fs::read(path).unwrap();
            let name = if k == 2 { "read lossy" } else { "read lossy with alpha" };
            report(name, read_lossy(&lossy, false));
            report(&format!("{name}, simple"), read_lossy(&lossy, true));
        }
        k += 1;
    }
}

fn read_lossy(bytes: &[u8], simple: bool) -> u64 {
    let mut best = u64::MAX;
    for _ in 0..RUNS {
        let mut options = WebPDecodeOptions::new();
        if simple {
            options.lossy_upsampling = UpsamplingMethod::Simple;
        }
        let start = Instant::now();
        let mut d = WebPDecoder::new_with_options(black_box(bytes), options).unwrap();
        let mut buf = vec![0u8; d.output_buffer_size().unwrap()];
        d.read_image(&mut buf).unwrap();
        best = best.min(start.elapsed().as_nanos() as u64);
        black_box(&buf);
    }
    best
}
