// Copyright 2026 The image-webp-rattle Authors
// SPDX-License-Identifier: GPL-3.0-only
//! Writes a small lossless WebP image and reads it back, and undoes a predictor transform with the proved code.
use webp::{ColorType, WebPDecoder, WebPEncoder};

fn main() {
    // A 16 × 8 RGBA gradient.
    let (width, height) = (16u32, 8u32);
    let mut pixels: Vec<u8> = Vec::new();
    for y in 0..height {
        for x in 0..width {
            pixels.push((x * 16) as u8);
            pixels.push((y * 32) as u8);
            pixels.push(128);
            pixels.push(255 - (x * 8) as u8);
        }
    }
    let mut file: Vec<u8> = Vec::new();
    WebPEncoder::new(&mut file).encode(&pixels, width, height, ColorType::Rgba8).unwrap();
    println!("wrote {} bytes for {} × {} RGBA pixels", file.len(), width, height);

    let mut decoder = WebPDecoder::new(file.as_slice()).unwrap();
    let mut buf = vec![0u8; decoder.output_buffer_size().unwrap()];
    decoder.read_image(&mut buf).unwrap();
    assert!(buf == pixels);
    let (w, h) = decoder.dimensions();
    println!("read back {} × {}, alpha {}, the same pixels", w, h, decoder.has_alpha());

    // Two pixels in the top row. The first is predicted from opaque black, so only its alpha changes; the second from
    // its left neighbour.
    let raw = [10u8, 20, 30, 40, 1, 2, 3, 4];
    let modes = [0u8, 1, 0, 0];
    let out = webp_transform::unpredict(&raw, 2, 2, &modes).unwrap();
    assert!(out == vec![10, 20, 30, 39, 11, 22, 33, 43]);
    println!("the predictor transform undone: {:?}", out);
}
