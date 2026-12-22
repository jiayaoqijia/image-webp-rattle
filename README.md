<p align="center">
  <img src="docs/logo.svg" width="112" alt="" />
</p>

<h1 align="center">image-webp-rattle</h1>

<p align="center">
  <strong>Lossless WebP images, read and written, with the four transforms and the numbers of the bitstream proved</strong>
  <br />
  The Rust crate <a href="https://github.com/image-rs/image-webp"><code>image-webp</code></a>, rewritten in <a href="https://github.com/anthropics/rattle">Rattle</a>
</p>

<p align="center">
  <a href="#formal-verification"><img src="https://img.shields.io/badge/proofs-machine--checked-brightgreen" alt="proofs: machine-checked" /></a>
  <img src="https://img.shields.io/badge/unsafe-none-brightgreen" alt="unsafe: none" />
  <img src="https://img.shields.io/badge/axioms-none-brightgreen" alt="axioms: none" />
  <a href="#tests"><img src="https://img.shields.io/badge/tested%20against%20image--webp%200.2.5-3000%20streams%2C%200%20different-blue" alt="tested against image-webp 0.2.5: 3000 streams, 0 different" /></a>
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
> **Tested, but not proved:** the bitstream code in `webp` itself: the RIFF header, the bit reader, the Huffman codes,
> the code lengths, the entropy-coded pixels, the copies and the color cache, and the whole encoder. It is Rust in
> Rattle's dialect, so it is proved free of undefined behaviour, and 3,000 streams are compared with the crate
> `image-webp` 0.2.5, with none different.
> **Proved:** what it calls to decide the pixels, in two libraries: the predictor, color, subtract-green and
> color-indexing transforms, the color table, and the lengths, distances, cache slots and sizes of the bitstream.
> **Missing:** lossy images, the extended format (VP8X) with its alpha chunk, animation and metadata. The
> [whole list](#what-is-missing) is below.

WebP is an image format of the web, with a lossy and a lossless kind. A lossless WebP file holds one VP8L bitstream:
up to four transforms that make the image easier to compress, then the pixels in Huffman codes, with copies of earlier
pixels and a small cache of recent colors. This library reads and writes that kind, with the names of the crate
`image-webp`. A prediction from the wrong neighbour, a multiplier taken as unsigned, an index read past the color
table or a copy one pixel off gives a wrong image, or in C a read out of bounds. Here the transforms and the numbers
have contracts that are proved, and the code that uses them is proved never to read or write out of bounds.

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
quickstart runs.

| Claim | Status |
|:--|:--|
| The predictor transform is undone as RFC 9649 says, for all 14 modes and the edges | **Proved** (`webp_transform`) |
| The color, subtract-green and color-indexing transforms are undone exactly, and the color table summed | **Proved** (`webp_transform`) |
| Prefix codes, distances, color cache slots and subsampled sizes are the specification's | **Proved** (`webp_codes`) |
| No program built here has undefined behaviour, whatever bytes it reads | **Proved** |
| The decoder gives what `image-webp` 0.2.5 gives, and refuses what it refuses | **Tested**: 3,000 streams, a fifth of them damaged: 0 different |
| `image-webp` reads back what this encoder writes | **Tested**: 400 images, all the same |
| The encoder emits the bytes that `image-webp` emits | **No claim**, though the benchmark's stream has the crate's length |
| Speed | **Measured**: see [Benchmarks](#benchmarks) |

## Features

- **Read** simple lossless files (`RIFF`, `WEBP`, `VP8L`) of any size that the format allows, up to 16384 × 16384,
  with every transform in any order, color caches of 2 to 2048 colors, Huffman groups by block, and copies at plane
  codes and plain distances.
- **Output** RGBA when the header says that the image has alpha, and RGB otherwise, as `image-webp` gives.
- **Recognise** lossy and extended files, so `dimensions`, `has_alpha`, `is_lossy` and `is_animated` work, and refuse
  to decode them with `UnsupportedFeature`.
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
bazel-bin/tests/vector_test/vector_test build/fixtures build/written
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

Every program that Bazel builds here, which are the example, the test and the benchmark, is proved to have no undefined
behaviour, with `webp` and every library below it: no read or write out of bounds, and no use of freed or uninitialised
memory. [SOUNDNESS.md](SOUNDNESS.md) says exactly what that covers.

### What is only tested

`webp/src` is Rust in Rattle's dialect, with no contracts. A panic there aborts the program, and none happened in any
test. The RIFF header, the bit reader, which emulates the crate's way of filling its buffer so that the same streams
fail, the building and reading of Huffman codes, the code lengths with their runs, the order of transforms, the
entropy-coded pixels, the copies, the color cache and the whole encoder are tested only.

### What the proofs rest on

- **The definitions** in each library's `specs`, and RFC 9649 as they read it.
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
| `webp`, in Rust's dialect | 1,290 | | | |

Most goals fell to the default tactic. Each transform's loop has an invariant that the output so far is the
specification's image up to that byte or pixel, and five short lemmas step each definition from `n` to `n + 1`. The
shifts by a block size went through a small `pow2` with its own contract, and the index of a packed pixel is bounded so
that every shift stays below 64. The bitstream code is a port of the crate's, read for read, so that it fails on the
same damaged streams.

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
    subgraph write["WebPEncoder::encode"]
        w1["to RGBA"] --> w2["subtract green, predict from above"]
        w2 --> w3["histograms, Huffman codes of up to 15 bits"]
        w3 --> w4["literals and runs, in a RIFF container"]
    end
```

The decoder reads the whole file, then the VP8L stream in the crate's order: the header, each transform with the
sub-image that it carries, then the main image's color cache, its Huffman groups and its pixels. It undoes the
transforms with the proved functions, last first. The encoder follows the crate's: subtract-green, a predictor
transform whose every block predicts from the pixel above, one Huffman code per channel, and runs of equal pixels as
copies at distance 1.

## API

| Item | What it does |
|:--|:--|
| `WebPDecoder::new(r)` | Reads a whole file from any `Read`, and its header |
| `dimensions()`, `has_alpha()`, `is_lossy()`, `is_animated()` | The header |
| `output_buffer_size()` | Width times height times 4 with alpha, or 3 without |
| `read_image(&mut buf)` | Decodes the image into `buf` |
| `WebPEncoder::new(w)`, `set_params(p)`, `encode(data, width, height, color)` | Writes a lossless file to any `Write` |
| `EncoderParams`, `ColorType` | As in `image-webp` 0.2.5 |
| `DecodingError`, `EncodingError` | The crate's variants that a lossless stream can give, and `UnsupportedFeature` |

### What is missing

- Lossy images (`VP8 `), and the extended format (`VP8X`) with its `ALPH` chunk, even when it holds a lossless image.
- Animation, ICC, EXIF and XMP, and `read_frame`.
- Lossy encoding, and the crate's `encode` of extended files.
- Proofs of the bitstream code in `webp/src`.

### How it differs

The API is a subset of that of `image-webp` 0.2.5, with the same names, but `WebPDecoder::new` takes any `Read` and
reads it whole, where the crate wants `BufRead + Seek`. The decoder accepts and refuses the same simple lossless streams
as the crate in every test. The encoder's output was the same length as the crate's in the benchmark, but nothing
promises the same bytes.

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

Rattle's own [two skills](https://github.com/anthropics/rattle/tree/3237c1496bb7566637d2bacf51c67d8c984d4e56/skills)
help with the language and its proofs, so install them too.

## Layout

```
webp/               the decoder and the encoder, in Rust's dialect
webp_transform/     the four transforms and the color table: src, specs, proofs
webp_codes/         prefix codes, distances, the color cache and sizes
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
3000 streams: 2539 decoded as image-webp 0.2.5 decodes them, 461 refused by both, 0 different; 400 written
image-webp 0.2.5 read 400 streams that the port wrote: 400 the same, 0 different
```

Every one of the 2,400 streams that weren't damaged decodes; the 461 refusals are damaged ones.

### Planted bugs

16 bugs were planted in the proved parts, one build each, with at least one in every transform of
`webp_transform` (the predictors, the color transform, subtract-green, the color index and its packing) and in every
function of `webp_codes`. The build refused all 16, each with an open goal or a proof that fails over a value; no log
says `has no field`. A harmless twin, the same code spelled another way, was accepted, and the originals build
again. Each bug and its refusal is in [evidence/planted-bugs.tsv](evidence/planted-bugs.tsv).

## Benchmarks

Time for a 512 × 512 RGBA image of smooth gradients with a little noise, and the lower the better. `Rust` is
`image-webp` 0.2.5 with its default settings, compiled by rustc 1.97 with LTO. Rattle always assumes a processor with
AVX2, and the last column lets rustc assume it too.

| Call | This crate | Rust | Rust with AVX2 |
|:--|--:|--:|--:|
| `encode` | 11.1 ms | **3.31 ms** | 3.44 ms |
| bytes written | 234,258 | 234,258 | 234,258 |
| `read_image`, own stream | 15.4 ms | **6.14 ms** | 6.42 ms |
| `read_image`, the stream of `image-webp` | 15.5 ms | | |

These are the best of 15 runs, on a shared cloud machine (Intel Xeon at 2.20 GHz) that was busy with other builds, so
the numbers are rough. This port is slower: about 2.5 times in reading and 3.4 times in writing. It reads the bits one
code at a time through the crate's buffer rules, undoes each transform into a new image through the proved functions,
which index with 128-bit arithmetic, and builds its Huffman codes with a quadratic search, so those are where to look
first. `bazel-bin/bench/bench` and `cargo run --release` in `bench/rust` run the two programs.

## FAQ

### Is the whole decoder proved?

No. The transforms and the numbers of the bitstream are proved, and the rest is proved free of undefined behaviour and
tested. A stream that makes the decoder return wrong pixels without breaking memory safety is possible in principle,
and only the tests speak against it.

### Is it ready for production?

No. See the warning at the top, and [SECURITY.md](SECURITY.md).

### Can I use it from Rust or C?

Not directly. Rattle builds Rattle programs, and `webp/src` is Rust only in Rattle's dialect. A Rust program can keep
using `image-webp`.

### How much memory does it need?

The whole file, the image at four bytes a pixel, and one copy of it for each transform. There is no limit beyond the
format's 16384 × 16384 pixels.

### Why is there no CI badge?

Checking the proofs needs a large Linux machine, so there is no CI. The quickstart is what a reviewer runs.

## Security

Please report security problems privately, as [SECURITY.md](SECURITY.md) says, and not in a public issue. RustSec lists
no advisory for `image-webp`.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md).

## License and credits

GPL-3.0-only, see [LICENSE](LICENSE). The crate `image-webp` is by the image-rs developers, under MIT or Apache 2.0.
[THIRD_PARTY.md](THIRD_PARTY.md) lists what this port follows from it, and RFC 9649. Rattle is by Anthropic.
