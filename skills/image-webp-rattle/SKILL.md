---
name: image-webp-rattle
description: "Use image-webp-rattle, a WebP decoder (lossless, lossy and extended with alpha) and lossless encoder for Rattle. Use when Rattle code (.rt or .rs files) reads WebP images or writes lossless ones, when porting Rust code that uses the `image-webp` crate, or when a proof needs the WebP lossless transforms, prefix codes or color cache, or VP8's boolean decoder step, inverse DCT and WHT, intra prediction, loop filters, YUV to RGB conversion or alpha filters."
license: GPL-3.0-only
---

# image-webp-rattle

Reads lossless (`VP8L`), lossy (`VP8 ` key frames) and extended (`VP8X`, with the `ALPH` chunk of a lossy image)
WebP files, and writes lossless ones, with the names of the Rust crate `image-webp` 0.2. What decides the pixels is
proved in three small libraries: `webp_transform` undoes the four lossless transforms and sums the color table,
`webp_codes` gives the lengths and distances of prefix codes, the distance of each code, the color cache's slot and the
size of subsampled images, and `webp_lossy` has VP8's boolean decoder step, the inverse WHT and DCT, every intra
prediction, the residue, the loop filters, YUV to RGB with both upsamplings, and the alpha filters. The bitstream code in `webp` is Rust in Rattle's dialect:
proved free of undefined behaviour, and tested against the crate `image-webp` 0.2.5, but without a contract that says
what it reads or writes.

## Set up

Rattle builds on x86-64 Linux only. On another system, work in a Linux machine that has a built checkout of
[Rattle](https://github.com/anthropics/rattle). This library is proved with Rattle's commit `3237c1496`.

1. Look for a checkout of `image-webp-rattle`. If there is none, clone
   `https://github.com/jiayaoqijia/image-webp-rattle.git` beside the project.
2. Add this to the project's `MODULE.bazel`, with the real paths. Every module has to use the same `rattle`.

   ```starlark
   bazel_dep(name = "rattle")
   local_path_override(module_name = "rattle", path = "../rattle/rattle")

   bazel_dep(name = "image_webp_rattle")
   local_path_override(module_name = "image_webp_rattle", path = "../image-webp-rattle")
   ```

3. Add `"@image_webp_rattle//webp"` to the `deps` of the target in `BUILD.bazel`, beside `"@rattle//library/std"`.
   Add `"@image_webp_rattle//webp_transform"`, `webp_codes` or `webp_lossy` too if your code calls them.

## Call it

[`example/src/main.rs`](../../example/src/main.rs) is a whole program that every build compiles and checks:

```rust
use webp::{ColorType, WebPDecoder, WebPEncoder};

let mut file: Vec<u8> = Vec::new();
WebPEncoder::new(&mut file).encode(&pixels, 16, 8, ColorType::Rgba8)?;   // rows of 16 * 4 bytes

let mut decoder = WebPDecoder::new(file.as_slice())?;
let mut buf = vec![0u8; decoder.output_buffer_size().unwrap()];
decoder.read_image(&mut buf)?;    // RGBA if decoder.has_alpha(), else RGB
```

- **All three kinds of still image.** Lossy chroma is upsampled bilinearly, or simply with
  `WebPDecoder::new_with_options(r, options)` where `options.lossy_upsampling = UpsamplingMethod::Simple` and
  `options` is `WebPDecodeOptions::new()`. An animated file gives `UnsupportedFeature`. ICC, EXIF and XMP chunks are
  skipped, and there are no accessors for them.
- **The output** has four bytes a pixel when the header's alpha bit is set, and three otherwise, as in the crate.
- **The encoder** takes `L8`, `La8`, `Rgb8` and `Rgba8`, and writes subtract-green, an optional predictor transform and
  one Huffman code per channel. `EncoderParams { use_lossy: true, .. }` gives `Unsupported`.
- The whole stream is read into memory first.

## Prove with it

`webp`'s own functions have no contracts, so a proof can't build on what they return. The proved libraries can be
called directly:

| Function | Contract, in terms of the library's `specs` |
|:--|:--|
| `webp_transform::unpredict(raw, width, bits, modes)` | `Some (unpredicted …)`: each byte plus its prediction from the bytes already decoded, for all 14 modes, exactly when `1 ≤ width ≤ 16384` and `bits ≤ 9` |
| `webp_transform::uncolor(d, width, bits, tdata)` | `Some (colored …)`: red and blue corrected by the signed multipliers of each block |
| `webp_transform::ungreen(d)` | `Some (greened …)`: green added back to red and blue |
| `webp_transform::unindex(d, width, height, table)` | `Some (indexed …)`: packed indices looked up in the table, 0 past its end |
| `webp_transform::sum_table(d)`, `pack_bits`, `delta`, `mode_pred` | The color table's differences summed, the packing, the color delta, one prediction |
| `webp_codes::prefix_extra`, `prefix_value`, `distance`, `cache_index`, `subsample` | The values of the lossless bitstream specification, `None` or 0 outside their range |
| `webp_lossy::bool_step(value, range, bit_count, prob)` | One bit of the boolean decoder and its new state, for a range of 128 to 255 and a count below 64 |
| `webp_lossy::iwht4x4(b)`, `idct4x4(b)` | `b.new ≡ iwht b.old`, `idct b.old`: RFC 6386's inverse transforms in wrapping 32-bit arithmetic |
| `webp_lossy::predict_*`, `dc_value`, `add_residue` | Each intra prediction of a 4 × 4 subblock from its 13 edge pixels, or of an n × n block (n at most the length of the borders given), and the clamped residue |
| `webp_lossy::simple_segment`, `subblock_filter`, `macroblock_filter` | `p.new ≡` the filter of eight pixels across an edge |
| `webp_lossy::yuv_to_rgb`, `fancy_row`, `simple_row` | The crate's conversion of a pixel, and of a row with its upsampling, when each chroma row has at least half the luma row's length, rounded up |
| `webp_lossy::unfilter_alpha(method, width, data)` | The alpha plane with its filter undone, for a width of at least 1 |

## Check your work

- `bazel run //PACKAGE:NAME.dev` lists open goals in seconds to minutes, but gives no verdict. Only `bazel build` with
  exit status 0 does.
- The first build also checks Rattle's standard library, which takes an hour or more on 8 cores.
- If a goal stays open, strengthen an invariant or add a lemma. Don't weaken a contract, and don't use `unproved`,
  `proved = False` or an axiom, because then the proof says nothing.
- Rattle's own `rattle` and `antt` skills explain contracts, invariants and tactics.

## License

The library is under GPL-3.0. Tell the user if their project isn't under a compatible license, because a program that
contains the library can then not be distributed.
