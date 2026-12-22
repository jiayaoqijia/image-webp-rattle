# Third-party sources

What is new here is under the [GNU General Public License, version 3](LICENSE). This page lists what comes from
elsewhere, and whose terms still hold for it.

## The Rust crate `image-webp`

Copyright the image-rs developers, under the [MIT](licenses/image-webp/LICENSE-MIT) or the
[Apache 2.0](licenses/image-webp/LICENSE-APACHE) license.

| Files | Follow |
|:--|:--|
| `webp/src/lib.rs`, `webp/src/decoder.rs` | The names of version 0.2.5's `WebPDecoder`, `WebPEncoder`, `EncoderParams`, `ColorType` and the two error types, and the checks of the RIFF header |
| `webp/src/lossless.rs`, `webp/src/bits.rs` | The order in which the crate reads a VP8L stream, its checks, the way its bit reader fills its buffer, and its fast paths, so that the same streams are accepted and refused. The code is new |
| `webp/src/encoder.rs` | The crate's lossless encoder: subtract-green, a predictor of the pixel above, one Huffman code a channel, runs as copies at distance 1, and its way of limiting code lengths to 15 bits |
| `webp_transform`, `webp_codes` | The crate's reading of the specification where it chooses: modes 14 and 15 change nothing, an index past the color table gives 0, and a distance below 1 becomes 1 |
| `webp/src/vp8_tables.rs`, and `COEFF_UPDATE_PROBS` in `tests/oracle/src/lossy.rs` | Copied from the crate's `src/lossy/common.rs`: the trees and default probabilities of the modes and tokens, the probabilities of their updates, the quantizer steps, the bands and the zigzag order. They are the tables of RFC 6386 |
| `webp/src/vp8.rs`, `webp/src/decoder.rs` | The order in which the crate reads a VP8 frame, its arithmetic decoder's way of loading bytes, its borders and filter parameters, and its reading of VP8X and ALPH chunks, so that the same streams are accepted and refused. The code is new |
| `webp_lossy` | The crate's arithmetic where it differs from RFC 6386: its shifts for DC, its fixed-point conversion to RGB and its bilinear upsampling |

`tests/oracle` and `bench/rust` depend on the crate, and `cargo` downloads it. No copy of it is in this repository.

## The WebP lossless bitstream specification

The transforms, prefix codes, the distance table, the color cache and the container follow
[RFC 9649](https://www.rfc-editor.org/rfc/rfc9649). The table of 120 distance codes in `webp/src/lossless.rs` and in the
oracle is the specification's, with 8 added to each horizontal offset. No other text of it is copied here.

## The VP8 data format

Lossy images follow [RFC 6386](https://www.rfc-editor.org/rfc/rfc6386), whose reference decoder is under a BSD license
that is printed in the RFC. The tables above come from it through the crate. No other text or code of it is copied
here.

## Needed to build

[Rattle](https://github.com/anthropics/rattle) and its standard library are under the Apache License 2.0. They aren't
part of this repository, but a program that you build contains parts of them.
