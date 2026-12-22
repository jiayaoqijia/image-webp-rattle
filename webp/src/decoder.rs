// Copyright 2026 The image-webp-rattle Authors
// SPDX-License-Identifier: GPL-3.0-only
//! The RIFF container of WebP. The simple lossless format is decoded; a lossy or an extended stream is recognised,
//! and refused when its image is read.

use std::io::Read;

use crate::lossless::LosslessDecoder;
use crate::DecodingError;

fn le32(b: &[u8], at: usize) -> Option<u32> {
    if at + 4 > b.len() {
        return None;
    }
    Some(b[at] as u32 | (b[at + 1] as u32) << 8 | (b[at + 2] as u32) << 16 | (b[at + 3] as u32) << 24)
}

fn fourcc(b: &[u8], at: usize) -> Option<[u8; 4]> {
    if at + 4 > b.len() {
        return None;
    }
    Some([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn eof() -> DecodingError {
    DecodingError::IoError(std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "stream ends early"))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Lossless,
    Lossy,
    Extended,
}

/// A WebP decoder over a whole stream.
pub struct WebPDecoder {
    data: Vec<u8>,
    width: u32,
    height: u32,
    has_alpha: bool,
    kind: Kind,
    animated: bool,
    /// Where the VP8L chunk's data begins and ends, cut at the end of the stream.
    start: usize,
    end: usize,
}

impl WebPDecoder {
    /// Reads the stream and its header.
    pub fn new<R: Read>(mut r: R) -> Result<WebPDecoder, DecodingError> {
        let mut data = Vec::new();
        r.read_to_end(&mut data)?;
        let riff = fourcc(&data, 0).ok_or_else(eof)?;
        let _riff_size = le32(&data, 4).ok_or_else(eof)?;
        if riff != *b"RIFF" {
            return Err(DecodingError::ChunkHeaderInvalid(riff));
        }
        let webp = fourcc(&data, 8).ok_or_else(eof)?;
        if webp != *b"WEBP" {
            return Err(DecodingError::ChunkHeaderInvalid(webp));
        }
        let chunk = fourcc(&data, 12).ok_or_else(eof)?;
        let size = le32(&data, 16).ok_or_else(eof)? as usize;
        let start = 20;
        let mut d = WebPDecoder {
            width: 0,
            height: 0,
            has_alpha: false,
            kind: Kind::Lossless,
            animated: false,
            start,
            end: if size < data.len() - start { start + size } else { data.len() },
            data: Vec::new(),
        };
        if chunk == *b"VP8L" {
            if data.len() < start + 1 {
                return Err(eof());
            }
            let signature = data[start];
            if signature != 0x2f {
                return Err(DecodingError::LosslessSignatureInvalid(signature));
            }
            let header = le32(&data, start + 1).ok_or_else(eof)?;
            if header >> 29 != 0 {
                return Err(DecodingError::VersionNumberInvalid((header >> 29) as u8));
            }
            d.width = (header & 0x3fff) + 1;
            d.height = ((header >> 14) & 0x3fff) + 1;
            d.has_alpha = (header >> 28) & 1 != 0;
        } else if chunk == *b"VP8 " {
            if data.len() < start + 10 {
                return Err(eof());
            }
            if data[start + 3..start + 6] != [0x9d, 0x01, 0x2a] {
                return Err(DecodingError::ChunkHeaderInvalid(chunk));
            }
            d.width = (data[start + 6] as u32 | (data[start + 7] as u32) << 8) & 0x3fff;
            d.height = (data[start + 8] as u32 | (data[start + 9] as u32) << 8) & 0x3fff;
            d.kind = Kind::Lossy;
        } else if chunk == *b"VP8X" {
            if data.len() < start + 10 {
                return Err(eof());
            }
            let flags = data[start];
            d.has_alpha = flags & 0b0001_0000 != 0;
            d.animated = flags & 0b0000_0010 != 0;
            d.width = (data[start + 4] as u32 | (data[start + 5] as u32) << 8 | (data[start + 6] as u32) << 16) + 1;
            d.height = (data[start + 7] as u32 | (data[start + 8] as u32) << 8 | (data[start + 9] as u32) << 16) + 1;
            d.kind = Kind::Extended;
        } else {
            return Err(DecodingError::ChunkHeaderInvalid(chunk));
        }
        d.data = data;
        Ok(d)
    }

    pub fn dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// Whether the output has an alpha channel: four bytes a pixel, else three.
    pub fn has_alpha(&self) -> bool {
        self.has_alpha
    }

    pub fn is_lossy(&self) -> bool {
        self.kind == Kind::Lossy
    }

    pub fn is_animated(&self) -> bool {
        self.animated
    }

    pub fn output_buffer_size(&self) -> Option<usize> {
        let per = if self.has_alpha { 4 } else { 3 };
        (self.width as usize).checked_mul(self.height as usize)?.checked_mul(per)
    }

    /// Decodes the image into `buf`, which must hold `output_buffer_size()` bytes: RGBA if `has_alpha()`, else RGB.
    pub fn read_image(&mut self, buf: &mut [u8]) -> Result<(), DecodingError> {
        if Some(buf.len()) != self.output_buffer_size() {
            return Err(DecodingError::ImageTooLarge);
        }
        match self.kind {
            Kind::Lossy => return Err(DecodingError::UnsupportedFeature("lossy images")),
            Kind::Extended => return Err(DecodingError::UnsupportedFeature("extended images")),
            Kind::Lossless => {}
        }
        let mut decoder = LosslessDecoder::new(&self.data[self.start..self.end]);
        if self.has_alpha {
            decoder.decode_frame(self.width, self.height, buf)
        } else {
            let mut rgba = vec![0u8; self.width as usize * self.height as usize * 4];
            decoder.decode_frame(self.width, self.height, &mut rgba)?;
            let mut p = 0;
            while p < self.width as usize * self.height as usize {
                buf[3 * p] = rgba[4 * p];
                buf[3 * p + 1] = rgba[4 * p + 1];
                buf[3 * p + 2] = rgba[4 * p + 2];
                p += 1;
            }
            Ok(())
        }
    }
}
