<p align="center">
  <img src="docs/logo.svg" width="112" alt="" />
</p>

<h1 align="center">image-webp-rattle</h1>

<p align="center">
  <strong>WebP images, lossless and lossy, with the transforms, the intra prediction, the loop filters and the color conversion proved</strong>
  <br />
  The Rust crate <a href="https://github.com/image-rs/image-webp"><code>image-webp</code></a>, rewritten in <a href="https://github.com/anthropics/rattle">Rattle</a>
</p>

<p align="center">
  <a href="#formal-verification"><img src="https://img.shields.io/badge/proofs-machine--checked-brightgreen" alt="proofs: machine-checked" /></a>
  <img src="https://img.shields.io/badge/unsafe-none-brightgreen" alt="unsafe: none" />
  <img src="https://img.shields.io/badge/axioms-none-brightgreen" alt="axioms: none" />
  <a href="#tests"><img src="https://img.shields.io/badge/tested%20against%20image--webp%200.2.5-107000%20streams%2C%200%20different-blue" alt="tested against image-webp 0.2.5: 107000 streams, 0 different" /></a>
  <a href="#security"><img src="https://img.shields.io/badge/status-research%2C%20unaudited-orange" alt="status: research, unaudited" /></a>
</p>

<p align="center">
  <a href="https://github.com/anthropics/rattle/tree/3237c1496bb7566637d2bacf51c67d8c984d4e56"><img src="https://img.shields.io/badge/Rattle-3237c1496-blue?logo=anthropic&amp;logoColor=white" alt="Rattle: 3237c1496" /></a>
  <a href="https://github.com/image-rs/image-webp"><img src="https://img.shields.io/badge/port%20of-image--webp-dea584?logo=rust&amp;logoColor=white" alt="port of: image-webp" /></a>
  <img src="https://img.shields.io/badge/platform-x86--64%20Linux-555555?logo=linux&amp;logoColor=white" alt="platform: x86-64 Linux" />
  <a href="#use-it-with-an-ai-model"><img src="https://img.shields.io/badge/AI%20skill-included-d97757?logo=claude&amp;logoColor=white" alt="AI skill: included" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0-a42e2b?logo=gnu&amp;logoColor=white" alt="license: GPL-3.0" /></a>
</p>

<p align="center">
  <a href="#quickstart">Quickstart</a> &middot;
  <a href="#formal-verification">Formal verification</a> &middot;
  <a href="#what-it-took">What it took</a> &middot;
  <a href="#design">Design</a> &middot;
  <a href="#api">API</a> &middot;
  <a href="#tests">Tests</a> &middot;
  <a href="#benchmarks">Benchmarks</a> &middot;
  <a href="#use-it-with-an-ai-model">AI skill</a> &middot;
  <a href="#faq">FAQ</a>
</p>

---

> [!WARNING]
> **This is a research project, and it isn't ready for production.** Rattle is itself a research preview, and
> nobody has audited this code for security. The interface may change without notice. Use it on inputs that you trust.

> [!IMPORTANT]
> **Tested, but not proved:** the bitstream code in `webp` itself. For lossless images: the bit reader, the Huffman
> codes, the code lengths, the entropy-coded pixels, the copies, the color cache and the whole encoder. For lossy
> images: the VP8 frame header, the partitions, the segments and quantizers, the modes, the reading and
> dequantization of the coefficient tokens, the order of the macroblocks with their borders, and when the loop filter
> runs. And the RIFF and VP8X containers with the ALPH chunk. It is Rust in Rattle's dialect, so it is proved free of
> undefined behaviour, and 7,000 streams in the quickstart, and 100,000 more lossy ones, are compared with the crate
> `image-webp` 0.2.5, with none different.
> **Proved:** what it calls to decide the pixels, in three libraries. For lossless images: the predictor, color,
> subtract-green and color-indexing transforms, the color table, and the lengths, distances, cache slots and sizes of
> the bitstream. For lossy images: the step of the boolean decoder, the inverse Walsh-Hadamard transform and DCT, all
> ten 4 × 4 predictions and the four of whole blocks, the residue, the simple and both normal loop filters, YUV to RGB
> with the bilinear and the simple upsampling, and the four filters of the alpha plane.
> **Limits:** reading takes 2 to 3 times as long as with the Rust crate, and an image is read whole before it is decoded.
> **Missing:** animation, the ICC, EXIF and XMP accessors, and lossy encoding. The [whole list](#what-is-missing) is
> below.

WebP is an image format of the web, with a lossy and a lossless kind. A lossless WebP file holds one VP8L bitstream:
up to four transforms that make the image easier to compress, then the pixels in Huffman codes, with copies of earlier
pixels and a small cache of recent colors. A lossy file holds a VP8 key frame: macroblocks of 16 × 16 pixels, each
predicted from its neighbours and corrected by an inverse DCT of coefficients that an arithmetic decoder reads, then
smoothed across block edges by a loop filter, in YUV with chroma at half size. An extended file can add an alpha plane
to a lossy image. This library reads all three, and writes lossless files, with the names of the crate `image-webp`. A
prediction from the wrong neighbour, a rounding one off in a filter tap, an index read past the color table or a copy
one pixel off gives a wrong image, or in C a read out of bounds. Here the arithmetic that decides the pixels has
contracts that are proved, and the code that uses it is proved never to read or write out of bounds.

```rust
use webp::{ColorType, WebPDecoder, WebPEncoder};

fn main() {
    let pixels: Vec<u8> = (0..16 * 8 * 4).map(|i| (i * 7) as u8).collect();
    let mut file: Vec<u8> = Vec::new();
    WebPEncoder::new(&mut file).encode(&pixels, 16, 8, ColorType::Rgba8).unwrap();

    let mut decoder = WebPDecoder::new(file.as_slice()).unwrap();
    let mut buf = vec![0u8; decoder.output_buffer_size().unwrap()];
    decoder.read_image(&mut buf).unwrap();
    assert!(buf == pixels && decoder.dimensions() == (16, 8));
}
```

That is a shorter form of [`example/src/main.rs`](example/src/main.rs), which every build compiles and checks, and the
quickstart runs. The example also reads a 24 × 20 lossy image with alpha that `image-webp` wrote, and checks the
pixels against what the crate decodes.

| Claim | Status |
|:--|:--|
| The predictor transform is undone as RFC 9649 says, for all 14 modes and the edges | **Proved** (`webp_transform`) |
| The color, subtract-green and color-indexing transforms are undone exactly, and the color table summed | **Proved** (`webp_transform`) |
| Prefix codes, distances, color cache slots and subsampled sizes are the specification's | **Proved** (`webp_codes`) |
| The step of VP8's boolean decoder, its inverse WHT and DCT, every intra prediction and the residue are RFC 6386's | **Proved** (`webp_lossy`) |
| The simple and the two normal loop filters, YUV to RGB with both upsamplings and the alpha filters are the crate's | **Proved** (`webp_lossy`) |
| No program built here has undefined behaviour, whatever bytes it reads | **Proved** |
| The lossless decoder gives what `image-webp` 0.2.5 gives, and refuses what it refuses | **Tested**: 3,000 streams, a fifth of them damaged: 0 different |
| The lossy decoder gives what `image-webp` 0.2.5 gives with both upsamplings, and refuses what it refuses | **Tested**: 4,000 streams in the quickstart and 100,000 more, a sixth of them damaged: 0 different |
| `image-webp` reads back what this encoder writes | **Tested**: 400 images, all the same |
| The encoder emits the bytes that `image-webp` emits | **No claim**, though the benchmark's stream has the crate's length |
| Speed | **Measured**: see [Benchmarks](#benchmarks) |

## Features

- **Read** lossless files (`VP8L`) of any size that the format allows, up to 16384 × 16384, with every transform in
  any order, color caches of 2 to 2048 colors, Huffman groups by block, and copies at plane codes and plain distances.
- **Read** lossy files (`VP8 `, key frames): segments, the simple and the normal loop filter at every level and
  sharpness with their deltas, 1 to 8 partitions, updated token probabilities, every intra mode, and sizes that aren't
  multiples of 16, with the bilinear upsampling of the chroma or, with `WebPDecodeOptions`, the simple one.
- **Read** extended files (`VP8X`) that hold either kind, and the `ALPH` chunk of a lossy image, raw or lossless, with
  each of its four filters. Unknown chunks and ICC, EXIF and XMP chunks are skipped, as the crate does.
- **Output** RGBA when the header says that the image has alpha, and RGB otherwise, as `image-webp` gives.
- **Refuse** animated files with `UnsupportedFeature`.
- **Write** `L8`, `La8`, `Rgb8` and `Rgba8` images, as the crate does: subtract-green, a predictor of the pixel above
  if asked, one Huffman code a channel of at most 15 bits, and runs as copies.
- No `unsafe`, no axioms.

## Quickstart

You need x86-64 Linux with AVX2, gcc, Python 3, Git, Rust with Cargo, and
[Bazelisk](https://bazel.build/install/bazelisk), installed as `bazel`. Rattle has no package manager and no binary
release, so build its compiler from source first. That takes four to six hours, needs [rustup](https://rustup.rs) and
32 GiB of memory, and has to be done once. Rattle's
[README](https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/rattle/README.md#building-from-source)
says more.

```
# Rattle, at the commit that this repository is proved with
git clone https://github.com/anthropics/rattle.git
git -C rattle checkout 3237c1496
(cd rattle/antt && rustup target add x86_64-unknown-linux-musl)
(cd rattle/rattle && ./bootstrap.sh)
```

Then get this repository beside it, check every proof, and run the tests. Cargo fetches the crates of the comparison,
at the versions of its lock file:

```bash
git clone https://github.com/jiayaoqijia/image-webp-rattle.git
cd image-webp-rattle
bazel build //...
bazel-bin/example/example

# Write the test streams and what image-webp 0.2.5 reads from them, read them here, and read what this port wrote
mkdir -p build
cargo run --locked --release --manifest-path tests/oracle/Cargo.toml >build/fixtures
cargo run --locked --release --manifest-path tests/oracle/Cargo.toml -- lossy >build/lossy
bazel-bin/tests/vector_test/vector_test build/fixtures build/written build/lossy
cargo run --locked --release --manifest-path tests/oracle/Cargo.toml -- check <build/written
```

The first build also checks the proofs of Rattle's standard library, which took about an hour on 8 cores. This
repository's own proofs take a few minutes more.

### In your own project

Add this to your `MODULE.bazel`, with the real paths:

```starlark
bazel_dep(name = "rattle")
local_path_override(module_name = "rattle", path = "../rattle/rattle")

bazel_dep(name = "image_webp_rattle")
local_path_override(module_name = "image_webp_rattle", path = "../image-webp-rattle")
```

Then put `"@image_webp_rattle//webp"` in a target's `deps`, beside `"@rattle//library/std"`, and the proved libraries,
such as `"@image_webp_rattle//webp_transform"`, if your code calls them.

## Formal verification

`bazel build` checks the proof of every contract, and makes no executable if one fails. The proved libraries rest on
definitions in their `specs` folders, which are plain arithmetic on natural numbers and lists. This is the core of the
predictor transform, from [`webp_transform/specs/Lib.antt`](webp_transform/specs/Lib.antt):

```
-- The prediction for byte n of an image w pixels wide, from the bytes before it, `d`. The top-left pixel predicts
-- opaque black, the rest of the top row its left neighbour, the left column the pixel above, and every other pixel
-- the mode in the green byte of its block in `modes`.
predict w bits modes d n =
    let c = n % 4 in
    let x = n / 4 % w in
    let y = n / 4 / w in
    let m = at modes ((y / 2 ^ bits * blocks w bits + x / 2 ^ bits) * 4 + 1) in
    cond (eqb y 0) (cond (eqb x 0) (cond (eqb c 3) 255 0) (at d (n - 4)))
      (cond (eqb x 0) (at d (n - 4 * w))
        (mode_pred m c (at d (n - 4)) (at d (n - 4 * w)) (at d (n - 4 * w + 4)) (at d (n - 4 * w - 4))
          (cond (eqb m 11) (select d (n - c - 4) (n - c - 4 * w) (n - c - 4 * w - 4)) false)))

-- The first n bytes of an image after the predictor transform is undone.
unpredicted w bits modes raw (suc n) =
    unpredicted w bits modes raw n
    ++ [ (at raw n + predict w bits modes (unpredicted w bits modes raw n) n) % 256 ]
```

`unpredict` in [`webp_transform/src/lib.rt`](webp_transform/src/lib.rt) builds the image a byte at a time, and its
contract says that the result is `unpredicted … (length raw)`. The other transforms are defined in the same way, a
pixel at a time.

The lossy side is stated over integers, as RFC 6386 writes it. This is the normal filter of an edge between
macroblocks, from [`webp_lossy/specs/Lib.antt`](webp_lossy/specs/Lib.antt), over the eight pixels p3 to q3 across the
edge:

```
-- The filter value before its rounding: 3 (q0 - p0), and p1 - q1 if the outer taps are used, each clamped.
base outer p =
    c (cond outer (c (sg (at p 2) -ℤ sg (at p 5))) (pos 0) +ℤ pos 3 *ℤ (sg (at p 4) -ℤ sg (at p 3)))

-- Between macroblocks without high variance: three pairs of pixels, by 27, 18 and 9 / 128 of the filter value.
wide_a k p = c (shr (pos k *ℤ base true p +ℤ pos 63) 7)

widened p =
    set (set (set (set (set (set p
        4 (us (sg (at p 4) -ℤ wide_a 27 p)))
        3 (us (sg (at p 3) +ℤ wide_a 27 p)))
        5 (us (sg (at p 5) -ℤ wide_a 18 p)))
        2 (us (sg (at p 2) +ℤ wide_a 18 p)))
        6 (us (sg (at p 6) -ℤ wide_a 9 p)))
        1 (us (sg (at p 1) +ℤ wide_a 9 p))

macroblock_filter t interior edge p =
    cond (should_filter interior edge p) (cond (hev t p) (adjusted true p) (widened p)) p
```

`macroblock_filter` in [`webp_lossy/src/lib.rt`](webp_lossy/src/lib.rt) works on bytes and signed 32-bit numbers, and
its contract says that the eight pixels after it are `macroblock_filter … p.old`.

```mermaid
flowchart LR
    src["<b>webp_*/src</b><br/>code with contracts"] --> rattle["<b>rattle</b><br/>the compiler"]
    specs["<b>webp_*/specs</b><br/>WebP arithmetic"] --> rattle
    stream["<b>webp/src</b><br/>bitstream code, Rust dialect"] --> rattle
    rattle --> goals["proof goals"]
    goals --> antt{"<b>AnTT</b><br/>the proof checker"}
    proofs["<b>webp_*/proofs</b><br/>answers to the goals"] --> antt
    antt -- "each goal is proved" --> exe["x86-64 executable"]
    antt -- "a goal is open" --> stop["no executable"]
    classDef good fill:#d3f9d8,stroke:#2b8a3e,color:#1b1b1b
    classDef bad fill:#ffe3e3,stroke:#c92a2a,color:#1b1b1b
    class exe good
    class stop bad
```

### What is proved

| Library | Function | Contract |
|:--|:--|:--|
| [`webp_transform`](webp_transform/src/lib.rt) | `unpredict(raw, width, bits, modes)` | `Some (unpredicted …)` exactly when `1 ≤ width ≤ 16384` and `bits ≤ 9`, else `None` |
| | `mode_pred(m, c, l, t, tr, tl, left)` | The prediction of each mode, with 12 and 13 clamped as the specification says |
| | `uncolor(d, width, bits, tdata)`, `delta(t, c)` | `Some (colored …)`: red and blue corrected by the signed multipliers of each block, blue with the new red |
| | `ungreen(d)` | `Some (greened …)`: green added to red and blue, when `d` is whole pixels |
| | `unindex(d, width, height, table)`, `pack_bits(size)` | `Some (indexed …)`: indices of 1, 2, 4 or 8 bits looked up in the table, 0 past its end |
| | `sum_table(d)` | `summed d (length d)`: each byte after the first pixel plus the byte four before it |
| [`webp_codes`](webp_codes/src/lib.rt) | `prefix_extra(code)`, `prefix_value(code, bits)` | The extra bits and the value of a length or distance prefix code, `None` from 40 on |
| | `distance(width, code, dx8, dy)` | The distance of a code: the table's offsets for 1 to 120, the code less 120 above, never below 1 |
| | `cache_index(r, g, b, a, bits)` | The color's slot in a cache of 2^bits colors, by the multiplicative hash of the specification |
| | `subsample(n, bits)` | The blocks of 2^bits pixels across `n`, rounded up |
| [`webp_lossy`](webp_lossy/src/lib.rt) | `bool_step(value, range, bit_count, prob)` | One bit of the boolean decoder, the new value, range and count, as RFC 6386 section 7 reads it, for a range of 128 to 255 |
| | `iwht4x4(b)`, `idct4x4(b)` | The inverse Walsh-Hadamard transform and the inverse DCT of section 14, with the crate's wrapping 32-bit arithmetic |
| | `predict_dc4`, `predict_tm`, `predict_ve`, `predict_he`, `predict_ld`, `predict_rd`, `predict_vr`, `predict_vl`, `predict_hd`, `predict_hu` | Each 4 × 4 prediction of section 12.3 from the 13 pixels on the subblock's edge |
| | `predict_v`, `predict_h`, `predict_tm_block`, `predict_dc`, `dc_value` | The predictions of a 16 × 16 or 8 × 8 block, DC with the crate's shifts and 128 with no neighbour |
| | `add_residue(pred, res)` | The prediction plus the residue, clamped to 0 to 255 |
| | `simple_segment`, `subblock_filter`, `macroblock_filter` | The simple filter and the normal filters inside and between macroblocks, of section 15, on eight pixels across an edge |
| | `yuv_to_rgb(y, u, v)`, `fancy_row(…)`, `simple_row(…)` | The crate's fixed-point conversion, and a row of RGB with the bilinear upsampling (9, 3, 3, 1) or the simple one |
| | `unfilter_alpha(method, width, data)` | The alpha plane with its horizontal, vertical or gradient filter undone, modulo 256 |

Every program that Bazel builds here, which are the example, the test and the benchmark, is proved to have no undefined
behaviour, with `webp` and every library below it: no read or write out of bounds, and no use of freed or uninitialised
memory. [SOUNDNESS.md](SOUNDNESS.md) says exactly what that covers.

### What is only tested

`webp/src` is Rust in Rattle's dialect, with no contracts. A panic there aborts the program, and none happened in any
test. These are tested only:

- The RIFF and VP8X containers, with the list of chunks and the ALPH chunk's header.
- For lossless images: the bit reader, which emulates the crate's way of filling its buffer so that the same streams
  fail, the building and reading of Huffman codes, the code lengths with their runs, the order of transforms, the
  entropy-coded pixels, the copies, the color cache and the whole encoder.
- For lossy images: the loading of bytes into the boolean decoder, which follows the crate's so that a stream cut
  short fails at the same place; the frame header; the segments, the quantizers and the filter parameters; the
  partitions; the trees of the modes and the tokens, their probabilities and contexts; dequantization in zigzag
  order; the borders of each macroblock; and the order in which the loop filter visits the edges.

### What the proofs rest on

- **The definitions** in each library's `specs`, and RFC 9649 and RFC 6386 as they read them. Where the crate
  differs from the RFC, as in the shifts of DC for chroma and the rounding of its color conversion, the definitions
  follow the crate.
- **The contracts.** A proof shows that the code does what they say, not that they say what you want.
- **AnTT**, which checks the proofs, **Rattle's front end** and its Rust dialect, which turn the source into the form
  that the proofs are about, the **machine model** of x86-64 and Linux, and **the build**: Rattle's executable, Bazel
  and its caches. [SOUNDNESS.md](SOUNDNESS.md) has the details.

## What it took

Lines, without comments and blank ones:

| Part | Code | Contracts | Specification | Proofs |
|:--|--:|--:|--:|--:|
| `webp_transform` | 228 | 33 | 95 | 68 |
| `webp_codes` | 53 | 7 | 15 | 4 |
| `webp_lossy` | 519 | 77 | 302 | 175 |
| `webp`, in Rust's dialect | 2,676, and 555 of tables | | | |

Most goals fell to the default tactic. Each transform's loop has an invariant that the output so far is the
specification's image up to that byte or pixel, and five short lemmas step each definition from `n` to `n + 1`. The
shifts by a block size went through a small `pow2` with its own contract, and the index of a packed pixel is bounded so
that every shift stays below 64. The bitstream code is a port of the crate's, read for read, so that it fails on the
same damaged streams.

In `webp_lossy`, the filters, transforms and predictions are straight-line code, and the default tactic proved most of
them with lemmas that turn signed shifts into floor division. The loops over a row of RGB, over a block of n × n and
over the alpha plane have invariants that the output so far is the specification's list up to that pixel. One goal,
the step of the bilinear row, was answered by hand: it reads eight chroma samples, and needed each read and the triple
of a pixel stated as its own equation.

## Design

```mermaid
flowchart TD
    subgraph read["WebPDecoder::read_image"]
        r1["RIFF, WEBP, VP8L header"] --> r2["transforms, each with its own sub-image"]
        r2 --> r3["color cache, Huffman groups, code lengths"]
        r3 --> r4["pixels: literals, copies (webp_codes), cache hits"]
        r4 --> r5["webp_transform: undo the transforms in reverse order"]
        r5 --> r6["RGBA, or RGB without alpha"]
    end
    subgraph lossy["read_image of a VP8 frame"]
        l1["frame header, segments, filter, partitions"] --> l2["each macroblock: modes, tokens (bool_step)"]
        l2 --> l3["dequantize, iwht4x4, idct4x4"]
        l3 --> l4["predict from the borders, add the residue"]
        l4 --> l5["loop filter over every edge"]
        l5 --> l6["fancy_row or simple_row; ALPH: unfilter_alpha"]
    end
    subgraph write["WebPEncoder::encode"]
        w1["to RGBA"] --> w2["subtract green, predict from above"]
        w2 --> w3["histograms, Huffman codes of up to 15 bits"]
        w3 --> w4["literals and runs, in a RIFF container"]
    end
```

The decoder reads the whole file, then the VP8L stream in the crate's order: the header, each transform with the
sub-image that it carries, then the main image's color cache, its Huffman groups and its pixels. It undoes the
transforms with the proved functions, last first. A VP8 frame is read as the crate reads it: the header, then the
macroblocks row by row, the rows taking their partitions in turn. Each macroblock's tokens are dequantized and
transformed, and its prediction from the borders of its neighbours is added. The loop filter then runs over the whole
frame, and the conversion to RGB a row at a time. The alpha of an extended file is read last, and its filter undone. The encoder follows the crate's: subtract-green, a predictor
transform whose every block predicts from the pixel above, one Huffman code per channel, and runs of equal pixels as
copies at distance 1.

## API

| Item | What it does |
|:--|:--|
| `WebPDecoder::new(r)` | Reads a whole file from any `Read`, and its header |
| `WebPDecoder::new_with_options(r, options)`, `WebPDecodeOptions`, `UpsamplingMethod` | The same, with the upsampling of lossy chroma: `Bilinear`, the default, or `Simple` |
| `dimensions()`, `has_alpha()`, `is_lossy()`, `is_animated()` | The header |
| `output_buffer_size()` | Width times height times 4 with alpha, or 3 without |
| `read_image(&mut buf)` | Decodes the image into `buf` |
| `WebPEncoder::new(w)`, `set_params(p)`, `encode(data, width, height, color)` | Writes a lossless file to any `Write` |
| `EncoderParams`, `ColorType` | As in `image-webp` 0.2.5 |
| `DecodingError`, `EncodingError` | The crate's variants that these streams can give, and `UnsupportedFeature` |

### What is missing

- Animation: `read_frame`, `num_frames`, `loop_count` and the rest. An animated file is refused.
- `icc_profile`, `exif_metadata` and `xmp_metadata`, and `set_memory_limit`. The chunks are skipped.
- Lossy encoding, and the crate's `encode` of extended files.
- Proofs of the bitstream code in `webp/src`.

### How it differs

The API is a subset of that of `image-webp` 0.2.5, with the same names, but `WebPDecoder::new` takes any `Read` and
reads it whole, where the crate wants `BufRead + Seek`. `WebPDecodeOptions` is made by `new()` rather than
`default()`. The decoder accepts and refuses the same lossless, lossy and extended streams as the crate in every test.
The encoder's output was the same length as the crate's in the benchmark, but nothing promises the same bytes.

## Use it with an AI model

[`skills/image-webp-rattle`](skills/image-webp-rattle/SKILL.md) is a skill for Claude Code and other tools that read
[Agent Skills](https://agentskills.io). It tells the model how to add the library to a project, what each function
promises, and what a proof can build on. In Claude Code:

```
/plugin marketplace add jiayaoqijia/image-webp-rattle
/plugin install image-webp-rattle@image-webp-rattle
```

Or copy the folder into your tool's folder of skills:

```bash
cp -r skills/image-webp-rattle ~/.claude/skills/
```

Then ask for what you need, for example:

> Save each frame of this simulation as a lossless WebP, and read one back to check it.

> Read these lossy WebP photographs with their alpha, and prove that my thumbnail code never reads past the buffer.

Rattle's own [two skills](https://github.com/anthropics/rattle/tree/3237c1496bb7566637d2bacf51c67d8c984d4e56/skills)
help with the language and its proofs, so install them too.

## Layout

```
webp/               the decoder and the encoder, in Rust's dialect
webp_transform/     the four transforms and the color table: src, specs, proofs
webp_codes/         prefix codes, distances, the color cache and sizes
webp_lossy/         VP8: the boolean decoder's step, transforms, prediction, loop filters, YUV, alpha filters
example/            the program above
tests/oracle/       writes the test streams, and reads them and this port's with image-webp 0.2.5
tests/vector_test/  reads them here and writes images of its own
bench/              the benchmark, and bench/rust for the crate
evidence/           the planted bugs
```

## Tests

The [oracle](tests/oracle/src/main.rs) writes 3,000 streams. A quarter come from the crate's own encoder, in each of the
four layouts, with and without its predictor. The rest come from a random VP8L writer of its own, at sizes up to 64 ×
48: up to four transforms in random order, with blocks of 4 to 512 pixels and every predictor mode, color tables of 1
to 256 colors, color caches of 2 to 2048 colors, Huffman groups by block, simple codes of one and two symbols, and
normal codes whose lengths use the repeat codes and a shortened count. Its pixels use literals, cache hits and copies at
both plane codes and plain distances. Every fifth stream is damaged: a flipped bit, a cut, or a random byte. It decodes
each with `image-webp` 0.2.5. The [vector test](tests/vector_test/src/main.rs) decodes every stream here and compares
the pixels, the size and the alpha, or that both refuse. It then writes 400 images of its own, in each layout and with
and without the predictor, and the oracle reads those back with `image-webp`. On Linux, from a fresh clone:

```
3000 lossless streams: 2539 decoded as image-webp 0.2.5 decodes them, 461 refused by both, 0 different; 400 written
image-webp 0.2.5 read 400 streams that the port wrote: 400 the same, 0 different
```

Every one of the 2,400 streams that weren't damaged decodes; the 461 refusals are damaged ones.

The oracle's `lossy` mode writes 4,000 lossy streams. A quarter come from the crate's lossy encoder, at random quality,
in each layout, so with and without alpha, some with EXIF. The rest come from a writer in
[`tests/oracle/src/lossy.rs`](tests/oracle/src/lossy.rs): a VP8 frame header written with a boolean encoder, whose
fields are all drawn at random, then random macroblock data, which the decoder reads as modes and tokens of every kind.
The header fields are segments with their quantizers, filter levels and map, the simple or the normal filter, every
level and sharpness, the filter deltas, 1, 2, 4 or 8 partitions, the quantizer with its five deltas, and updates of the
token probabilities. The data's density is drawn too, from blocks that end at once to blocks full of large
coefficients. The sizes run from 1 × 1 to 260 × 200, so most aren't multiples of 16. Half sit in a VP8X container,
most with an ALPH chunk, raw or lossless, with each of the four filters, and some with ICC, EXIF, XMP or unknown
chunks, in shuffled order, or with a RIFF size that leaves the last chunk out. A sixth are damaged: flipped bits, a cut, or a random byte. The vector test decodes each
with both upsamplings and compares:

```
4000 lossy streams: 3372 decoded as image-webp 0.2.5 decodes them with both upsamplings, 628 refused by both, 0 different
```

The refusals are mostly damaged streams, and also those that the writer makes wrong on purpose: a size of 0, a color
space of 1, a canvas that isn't the frame's size, a missing chunk, or an alpha chunk with a method that doesn't exist.
With `lossy 5000 SEED` the oracle draws other streams. 20 seeds, 100,000 streams in all, gave 83,806 decoded alike,
16,194 refused by both, and 0 different.

### Planted bugs

16 bugs were planted in the proved parts of the lossless side, one build each, with at least one in every transform
of `webp_transform` (the predictors, the color transform, subtract-green, the color index and its packing) and in
every function of `webp_codes`. 42 more were planted in `webp_lossy`, at least one in every function: the boolean
decoder's step and its shift, both transforms, both averages, each of the fourteen predictions, TrueMotion's clamp, DC's
shift and its 128, the residue, every loop filter and each of its tests, the clamp and the offsets of the color
conversion, the bilinear weights, the neighbouring sample, both upsamplings and the three alpha filters. The build
refused all 58. 57 of them count, each with an open goal of a contract: no log says `has no field`. The 58th, near and
far swapped in `fancy_row`, was refused because the hand-written step of that loop no longer fits the code, which
shows a bug but not where, so it isn't counted; `fancy_row`'s parts have bugs of their own that count. Three harmless
twins, the same code spelled another way, were accepted, and the originals build again. Each bug and its refusal is in
[evidence/planted-bugs.tsv](evidence/planted-bugs.tsv).

The frame code of `webp/src` is tested only, so its bugs are for the comparison to catch. 12 were planted there: in
the token categories, the floor of the second-order quantizer, the quantizers of segments, the sharpness, the
threshold of high variance, the pixels to the top right of the last macroblock, the chroma border, the partition of a
row, the virtual zero byte at the end of a partition, the rows of the bilinear upsampling, the alpha chunk's filter
and the end of the list of chunks. The comparison caught 11, with 7 to 1,696 of the 4,000 lossy streams different.
The twelfth, which keeps the chroma column to the left from one row of macroblocks to the next, changes nothing: that
column is never read at the left edge, where 129 stands in for it. The list of chunks that runs 8 bytes too far was
missed at first, since no stream had a chunk past its RIFF size, and the oracle now writes such streams.

## Benchmarks

Time for a 512 × 512 image of smooth gradients with a little noise, and the lower the better. The lossy streams are
the crate's own, at quality 80, of the image without and with alpha. `Rust` is `image-webp` 0.2.5 with its default
settings, compiled by rustc 1.97 with LTO. Rattle always assumes a processor with AVX2, and the last column lets rustc
assume it too.

| Call | This crate | Rust | Rust with AVX2 |
|:--|--:|--:|--:|
| `encode` | 10.0 ms | 3.29 ms | **3.32 ms** |
| bytes written | 234,258 | 234,258 | 234,258 |
| `read_image`, own stream | 17.8 ms | 5.83 ms | **5.72 ms** |
| `read_image`, the stream of `image-webp` | 17.8 ms | | |
| `read_image`, lossy | 17.7 ms | 7.75 ms | **7.54 ms** |
| `read_image`, lossy, simple upsampling | 16.6 ms | 7.52 ms | **7.32 ms** |
| `read_image`, lossy with alpha | 32.2 ms | 10.7 ms | **10.1 ms** |
| `read_image`, lossy with alpha, simple upsampling | 31.1 ms | 11.4 ms | **10.4 ms** |

These are the best of 15 runs, on a shared cloud machine (Intel Xeon at 2.20 GHz) that was busy with other builds, so
the numbers are rough; each is the best of five such runs. This port is slower: about 3 times in reading and in
writing lossless images. It
reads the bits one code at a time through the crate's buffer rules, undoes each transform into a new image through the
proved functions, which index with 128-bit arithmetic, and builds its Huffman codes with a quadratic search, so those
are where to look first. Reading a lossy image is about 2.3 times slower, and with alpha 3 times, since the alpha plane goes through the
lossless decoder and then `unfilter_alpha`, which builds a new list a value at a time. The frame code copies each
block into a small array to call the proved functions, which build their results as new vectors; those copies are
where to look first. `bazel-bin/bench/bench` and `cargo run --release` in `bench/rust` run the two programs.

## FAQ

### Is the whole decoder proved?

No. The transforms, the predictions, the filters, the color conversion and the numbers of the bitstream are proved,
and the rest is proved free of undefined behaviour and tested. A stream that makes the decoder return wrong pixels without breaking memory safety is possible in principle,
and only the tests speak against it.

### Is it ready for production?

No. See the warning at the top, and [SECURITY.md](SECURITY.md).

### Can I use it from Rust or C?

Not directly. Rattle builds Rattle programs, and `webp/src` is Rust only in Rattle's dialect. A Rust program can keep
using `image-webp`.

### How much memory does it need?

For a lossless image, the whole file, the image at four bytes a pixel, and one copy of it for each transform. For a
lossy one, the whole file, the three planes rounded up to whole macroblocks, and the output. There is no limit beyond
the format's 16384 × 16384 pixels.

### Why is there no CI badge?

Checking the proofs needs a large Linux machine, so there is no CI. The quickstart is what a reviewer runs.

## Security

Please report security problems privately, as [SECURITY.md](SECURITY.md) says, and not in a public issue. RustSec lists
no advisory for `image-webp`.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md).

## License and credits

GPL-3.0-only, see [LICENSE](LICENSE). The crate `image-webp` is by the image-rs developers, under MIT or Apache 2.0.
[THIRD_PARTY.md](THIRD_PARTY.md) lists what this port follows from it, and RFC 9649 and RFC 6386. Rattle is by Anthropic.
