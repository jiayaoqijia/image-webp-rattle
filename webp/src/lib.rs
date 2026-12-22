// Copyright 2026 The image-webp-rattle Authors
// SPDX-License-Identifier: GPL-3.0-only
//! WebP images: a decoder of lossless (VP8L) and lossy (VP8 key frames) streams, simple or extended (VP8X) with the
//! alpha of a lossy image in an ALPH chunk, and an encoder that writes lossless streams. The names follow the Rust
//! crate `image-webp` 0.2.5.
//!
//! The container, the bitstreams, the Huffman codes, the frame of VP8 and the order of the steps are tested Rust in
//! Rattle's dialect. They call proved functions for what decides the pixels: the four transforms in
//! `webp_transform`; the values of prefix codes, distances in the plane and the slots of the color cache in
//! `webp_codes`; and in `webp_lossy` the step of VP8's boolean decoder, its two inverse transforms, every intra
//! prediction, the residue, the three loop filters, the conversion to RGB with both upsamplings and the filters of
//! the alpha plane.
#![forbid(unsafe_code)]

mod bits;
mod decoder;
mod encoder;
mod huffman;
mod lossless;
mod vp8;
mod vp8_tables;

pub use decoder::{UpsamplingMethod, WebPDecodeOptions, WebPDecoder};
pub use encoder::{EncoderParams, WebPEncoder};

use std::io;

/// Why a stream couldn't be decoded.
#[derive(Debug)]
pub enum DecodingError {
    IoError(io::Error),
    /// The stream doesn't begin with RIFF and WEBP, or a chunk header is wrong.
    ChunkHeaderInvalid([u8; 4]),
    /// The VP8 frame's start code isn't 9d 01 2a.
    Vp8MagicInvalid([u8; 3]),
    /// The VP8 frame's color space isn't 0.
    ColorSpaceInvalid(u8),
    /// An extended stream lacks a chunk that its flags or its kind call for.
    ChunkMissing,
    /// An ANMF chunk is shorter than its header.
    InvalidChunkSize,
    /// The ALPH chunk names a preprocessing other than 0 and 1.
    InvalidAlphaPreprocessing,
    /// The ALPH chunk names a compression other than 0 and 1.
    InvalidCompressionMethod,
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
    /// Animated images and VP8 inter frames, which this port doesn't decode.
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
