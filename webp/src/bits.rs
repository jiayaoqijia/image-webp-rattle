// Copyright 2026 The image-webp-rattle Authors
// SPDX-License-Identifier: GPL-3.0-only
//! The bits of a VP8L chunk, least significant first. The buffer is filled as `image-webp` fills it from a reader
//! that holds the whole chunk: eight bytes at a time while eight remain, then byte by byte. A read that needs more
//! bits than the buffer holds is an error, as there.

use crate::DecodingError;

pub(crate) struct BitReader<'a> {
    data: &'a [u8],
    pos: usize,
    buffer: u64,
    pub(crate) nbits: u8,
}

impl<'a> BitReader<'a> {
    pub(crate) fn new(data: &'a [u8]) -> BitReader<'a> {
        BitReader { data, pos: 0, buffer: 0, nbits: 0 }
    }

    pub(crate) fn fill(&mut self) {
        let rest = self.data.len() - self.pos;
        if rest >= 8 {
            let mut lookahead: u64 = 0;
            let mut i = 0;
            while i < 8 {
                lookahead |= (self.data[self.pos + i] as u64) << (8 * i);
                i += 1;
            }
            self.pos += ((63 - self.nbits) / 8) as usize;
            if self.nbits < 64 {
                self.buffer |= lookahead << self.nbits;
            }
            self.nbits |= 56;
        } else {
            while self.pos < self.data.len() && self.nbits < 56 {
                self.buffer |= (self.data[self.pos] as u64) << self.nbits;
                self.nbits += 8;
                self.pos += 1;
            }
        }
    }

    pub(crate) fn peek(&self, num: u8) -> u64 {
        if num >= 64 {
            self.buffer
        } else {
            self.buffer & ((1u64 << num) - 1)
        }
    }

    pub(crate) fn peek_full(&self) -> u64 {
        self.buffer
    }

    pub(crate) fn consume(&mut self, num: u8) -> Result<(), DecodingError> {
        if self.nbits < num {
            return Err(DecodingError::BitStreamError);
        }
        if num >= 64 {
            self.buffer = 0;
        } else {
            self.buffer >>= num;
        }
        self.nbits -= num;
        Ok(())
    }

    pub(crate) fn read_bits(&mut self, num: u8) -> Result<u32, DecodingError> {
        if self.nbits < num {
            self.fill();
        }
        let value = self.peek(num) as u32;
        self.consume(num)?;
        Ok(value)
    }
}
