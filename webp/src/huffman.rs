// Copyright 2026 The image-webp-rattle Authors
// SPDX-License-Identifier: GPL-3.0-only
//! Canonical Huffman codes of lossless WebP, as in DEFLATE: codes are given by their lengths, and read one bit at a
//! time from the most significant bit of the code. Codes of up to 10 bits are read from a table; longer ones are
//! decoded bit by bit from the counts of each length.

use crate::bits::BitReader;
use crate::DecodingError;

const TABLE_BITS: u8 = 10;
const LONG: u16 = 0xffff;

pub(crate) enum HuffmanTree {
    Single(u16),
    Table { mask: u16, table: Vec<u16>, counts: [u16; 16], symbols: Vec<u16> },
}

impl HuffmanTree {
    pub(crate) fn single(symbol: u16) -> HuffmanTree {
        HuffmanTree::Single(symbol)
    }

    pub(crate) fn two(zero: u16, one: u16) -> HuffmanTree {
        let mut counts = [0u16; 16];
        counts[1] = 2;
        HuffmanTree::Table { mask: 1, table: vec![(1 << 12) | zero, (1 << 12) | one], counts, symbols: vec![zero, one] }
    }

    /// The code with these lengths, one for each symbol; 0 means that a symbol has no code. A single code gives the
    /// symbol without reading a bit. No code, or lengths that don't fill the code space exactly, are an error.
    pub(crate) fn build(lengths: &[u16]) -> Result<HuffmanTree, DecodingError> {
        let mut histogram = [0u16; 16];
        let mut num_symbols = 0;
        let mut first = 0;
        let mut s = 0;
        while s < lengths.len() {
            let len = lengths[s] as usize;
            if len > 15 {
                return Err(DecodingError::HuffmanError);
            }
            histogram[len] += 1;
            if len != 0 {
                if num_symbols == 0 {
                    first = s;
                }
                num_symbols += 1;
            }
            s += 1;
        }
        if num_symbols == 0 {
            return Err(DecodingError::HuffmanError);
        }
        if num_symbols == 1 {
            return Ok(HuffmanTree::Single(first as u16));
        }
        let mut max_length = 15;
        while max_length > 1 && histogram[max_length] == 0 {
            max_length -= 1;
        }
        let mut used: u32 = 0;
        let mut i = 1;
        while i <= max_length {
            used = (used << 1) + histogram[i] as u32;
            i += 1;
        }
        if used != 1 << max_length {
            return Err(DecodingError::HuffmanError);
        }
        // The first code of each length.
        let mut next = [0u32; 16];
        let mut code = 0u32;
        let mut len = 1;
        while len <= 15 {
            code = (code + histogram[len - 1] as u32 * (len > 1) as u32) << 1;
            next[len] = code;
            len += 1;
        }
        let table_bits = if max_length < TABLE_BITS as usize { max_length } else { TABLE_BITS as usize };
        let size = 1usize << table_bits;
        let mut table = vec![LONG; size];
        let mut counts = [0u16; 16];
        let mut symbols = Vec::new();
        let mut len = 1;
        while len <= max_length {
            counts[len] = histogram[len];
            let mut s = 0;
            while s < lengths.len() {
                if lengths[s] as usize == len {
                    symbols.push(s as u16);
                    let c = next[len];
                    next[len] += 1;
                    if len <= table_bits {
                        // The code's bits, first bit lowest, as they come from the stream.
                        let mut r = 0usize;
                        let mut b = 0;
                        while b < len {
                            r |= (((c >> (len - 1 - b)) & 1) as usize) << b;
                            b += 1;
                        }
                        let mut at = r;
                        while at < size {
                            table[at] = ((len as u16) << 12) | s as u16;
                            at += 1 << len;
                        }
                    }
                }
                s += 1;
            }
            len += 1;
        }
        Ok(HuffmanTree::Table { mask: (size - 1) as u16, table, counts, symbols })
    }

    pub(crate) fn is_single(&self) -> bool {
        match self {
            HuffmanTree::Single(_) => true,
            _ => false,
        }
    }

    pub(crate) fn read_symbol(&self, br: &mut BitReader) -> Result<u16, DecodingError> {
        match self {
            HuffmanTree::Single(s) => Ok(*s),
            HuffmanTree::Table { mask, table, counts, symbols } => {
                let v = br.peek_full();
                let e = table[(v as u16 & *mask) as usize];
                if e != LONG {
                    br.consume((e >> 12) as u8)?;
                    return Ok(e & 0xfff);
                }
                // Bit by bit, as in zlib's puff.
                let mut code: u32 = 0;
                let mut first: u32 = 0;
                let mut index: u32 = 0;
                let mut len = 1;
                while len <= 15 {
                    code |= ((v >> (len - 1)) & 1) as u32;
                    let count = counts[len] as u32;
                    if code < first + count {
                        br.consume(len as u8)?;
                        return Ok(symbols[(index + code - first) as usize]);
                    }
                    index += count;
                    first = (first + count) << 1;
                    code <<= 1;
                    len += 1;
                }
                Err(DecodingError::HuffmanError)
            }
        }
    }

    /// The length and symbol of the next code, if the table gives it.
    pub(crate) fn peek_symbol(&self, br: &BitReader) -> Option<(u8, u16)> {
        match self {
            HuffmanTree::Single(s) => Some((0, *s)),
            HuffmanTree::Table { mask, table, .. } => {
                let e = table[(br.peek_full() as u16 & *mask) as usize];
                if e != LONG {
                    Some(((e >> 12) as u8, e & 0xfff))
                } else {
                    None
                }
            }
        }
    }
}
