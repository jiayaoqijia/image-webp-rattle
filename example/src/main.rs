// Copyright 2026 The image-webp-rattle Authors
// SPDX-License-Identifier: GPL-3.0-only
//! Writes a small lossless WebP image and reads it back, reads a small lossy one with alpha, and calls two proved
//! functions: the predictor transform of lossless images and the inverse DCT of lossy ones.
use webp::{ColorType, WebPDecoder, WebPEncoder};

/// A 24 × 20 lossy image with alpha, as `image-webp` 0.2.5 writes it at quality 60: VP8X, ALPH (lossless), VP8.
const LOSSY: [u8; 274] = [
    82, 73, 70, 70, 10, 1, 0, 0, 87, 69, 66, 80, 86, 80, 56, 88, 10, 0, 0, 0, 16, 0, 0, 0,
    23, 0, 0, 19, 0, 0, 65, 76, 80, 72, 55, 0, 0, 0, 1, 205, 85, 32, 34, 2, 30, 8, 36, 0,
    0, 0, 0, 128, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 1, 4, 48, 16, 17, 233, 42, 55, 2, 0, 86, 80,
    56, 32, 171, 0, 0, 0, 48, 1, 0, 157, 1, 42, 24, 0, 20, 0, 15, 248, 102, 0, 0, 15, 37, 88,
    0, 254, 230, 79, 222, 191, 249, 43, 234, 39, 255, 184, 54, 127, 250, 211, 61, 195, 43, 207, 114, 159, 164, 63,
    19, 71, 247, 15, 66, 224, 254, 155, 255, 254, 152, 175, 15, 127, 254, 233, 143, 127, 191, 188, 251, 31, 255, 234,
    206, 124, 15, 209, 31, 194, 186, 255, 255, 69, 55, 73, 126, 103, 95, 224, 63, 45, 63, 251, 160, 159, 251, 158,
    2, 223, 255, 115, 183, 63, 184, 203, 244, 233, 51, 249, 55, 237, 29, 252, 46, 99, 254, 77, 255, 255, 158, 143,
    243, 253, 253, 178, 187, 109, 165, 110, 249, 53, 22, 205, 255, 175, 222, 27, 124, 95, 255, 143, 127, 143, 127, 243,
    152, 255, 205, 238, 63, 255, 57, 143, 252, 230, 63, 243, 115, 169, 126, 35, 42, 89, 174, 244, 98, 53, 82, 254,
    23, 49, 255, 38, 244, 29, 120, 102, 128, 0,
];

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

    // The lossy file. `image-webp` 0.2.5 decodes from it pixels whose bytes sum to 262139, the first 17, 22, 159, 255.
    let mut decoder = WebPDecoder::new(LOSSY.as_slice()).unwrap();
    let mut buf = vec![0u8; decoder.output_buffer_size().unwrap()];
    decoder.read_image(&mut buf).unwrap();
    let mut sum: u64 = 0;
    for b in &buf {
        sum += *b as u64;
    }
    assert!(decoder.dimensions() == (24, 20) && decoder.has_alpha() && decoder.is_lossy());
    assert!(sum == 262139 && buf[..4] == [17, 22, 159, 255]);
    println!("read a lossy {} × {} image with alpha, whose bytes sum to {}", 24, 20, sum);

    // A block with only its DC coefficient: the inverse DCT spreads it evenly, (80 + 4) / 8 in each pixel.
    let mut block = [0i32; 16];
    block[0] = 80;
    webp_lossy::idct4x4(&mut block);
    assert!(block == [10; 16]);
    println!("the inverse DCT of a DC of 80: {:?}", block);
}
