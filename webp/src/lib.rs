// Copyright 2026 The image-webp-rattle Authors
// SPDX-License-Identifier: GPL-3.0-only
//! Lossless WebP images: a decoder of the simple lossless format (RIFF, WEBP, VP8L) and an encoder that writes it.
//! The names follow the Rust crate `image-webp` 0.2.5.
//!
//! The container, the bitstream, the Huffman codes and the order of the steps are tested Rust in Rattle's dialect.
//! They call proved functions for what decides the pixels: the four transforms in `webp_transform`, and the values
//! of prefix codes, distances in the plane and the slots of the color cache in `webp_codes`.
#![forbid(unsafe_code)]

mod bits;
mod decoder;
mod encoder;
mod huffman;
mod lossless;

pub use decoder::WebPDecoder;
pub use encoder::{EncoderParams, WebPEncoder};

use std::io;

/// Why a stream couldn't be decoded.
#[derive(Debug)]
pub enum DecodingError {
    IoError(io::Error),
    /// The stream doesn't begin with RIFF and WEBP, or a chunk header is wrong.
    ChunkHeaderInvalid([u8; 4]),
    /// The VP8L signature byte isn't 0x2f.
    LosslessSignatureInvalid(u8),
    /// The VP8L version isn't 0.
    VersionNumberInvalid(u8),
    /// The sizes in the container and in the bitstream differ.
    InconsistentImageSizes,
    /// A transform appears twice.
    TransformError,
    /// The color cache has a size outside 1 to 11 bits.
    InvalidColorCacheBits(u8),
    /// A Huffman code is empty or incomplete.
    HuffmanError,
    /// The bitstream ends early or holds a value that isn't allowed.
    BitStreamError,
    /// The buffer has the wrong size.
    ImageTooLarge,
    /// Lossy, extended or animated images, which this port doesn't decode.
    UnsupportedFeature(&'static str),
}

impl From<io::Error> for DecodingError {
    fn from(e: io::Error) -> DecodingError {
        DecodingError::IoError(e)
    }
}

/// Why an image couldn't be encoded.
#[derive(Debug)]
pub enum EncodingError {
    IoError(io::Error),
    /// The width or the height is 0 or above 16384, or the data has the wrong length.
    InvalidDimensions,
    /// Lossy encoding, which this port doesn't do.
    Unsupported,
}

impl From<io::Error> for EncodingError {
    fn from(e: io::Error) -> EncodingError {
        EncodingError::IoError(e)
    }
}

/// The layout of the pixels given to the encoder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorType {
    L8,
    La8,
    Rgb8,
    Rgba8,
}
