# What the proofs show

Rattle checks a proof about each program that it builds. This page says what the proofs here claim, what they rest on
and what they leave open. Rattle's own [threat
model](https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/rattle/docs/THREAT_MODEL.md)
has the details.

## What is proved

**The four transforms are undone exactly.** In [`webp_transform`](webp_transform/src/lib.rt):

- `unpredict` adds to each byte the prediction of its block's mode, from the bytes already decoded, as section 4.1 of
  RFC 9649 says: opaque black for the first pixel, the left pixel along the top row, the pixel above down the left
  column, and modes 0 to 13 elsewhere, with predictor 11's choice by the sum of four distances, and 12 and 13 clamped.
  Modes 14 and 15 add nothing, as in `image-webp`.
- `uncolor` adds the products of the signed multipliers of each block to red and blue, blue with the new red.
- `ungreen` adds green back to red and blue.
- `unindex` looks up packed indices of 1, 2, 4 or 8 bits in the color table, and gives 0 past its end.
- `sum_table` sums the differences of a color table.

Each gives `None` exactly when its arguments are out of range: a width of 0 or above 16384, more than 9 bits a block,
or a buffer that isn't whole pixels.

**The numbers of the bitstream are exact.** In [`webp_codes`](webp_codes/src/lib.rt): the extra bits and the value of
each length and distance prefix code, the distance of each distance code in an image of a given width (the table's 120
short codes and the plain ones, never below 1), the slot of a color in a color cache of 2 to 2048 entries, and the size
of a subsampled image.

**The arithmetic of lossy images is RFC 6386's, computed as the crate computes it.** In
[`webp_lossy`](webp_lossy/src/lib.rt):

- `bool_step` decodes one bit of the boolean decoder from its value, range and count, and normalises the range, as
  section 7 says. Its `requires` asks for a range of 128 to 255 and a count of 0 to 63, which the decoder keeps.
- `iwht4x4` and `idct4x4` are the inverse transforms of section 14, with the crate's wrapping 32-bit arithmetic and its
  constants 20091 and 35468.
- The ten predictions of a 4 × 4 subblock, from the 13 pixels on its edge, and the four of a 16 × 16 luma or 8 × 8
  chroma block, as section 12 says, with the crate's shifts for DC and 128 with no neighbour. `add_residue` adds the
  residue and clamps.
- `simple_segment`, `subblock_filter` and `macroblock_filter` are the loop filters of section 15 on the eight pixels
  across an edge, with their tests of the edge, the interior and high variance.
- `yuv_to_rgb` is the crate's fixed-point conversion, and `fancy_row` and `simple_row` give a row of RGB with its
  bilinear (9, 3, 3, 1) and its simple upsampling.
- `unfilter_alpha` undoes the horizontal, vertical and gradient filters of an alpha plane, modulo 256.

Each contract states the whole result, as a function of the inputs, in [`webp_lossy/specs`](webp_lossy/specs/Lib.antt).

**Every program that Bazel builds here has no undefined behaviour, whatever its input.** Those are the ones in
`example`, `tests/vector_test` and `bench`. None reads or writes out of bounds, or uses freed or uninitialised memory.

- The proof covers a program with every crate below it: `webp`, the three proved libraries and Rattle's standard
  library. Where `webp/src` calls a proved function, the proof shows that it meets the function's `requires`: a block
  as long as the prediction needs, chroma rows as long as half the luma row, a width of at least 1 for the alpha plane.
  The decoder tests the range and the count before each step of `bool_step`; the test never fails, and only says what
  the decoder keeps.
- It reaches down to the x86-64 executable.
- No crate here has `unsafe` code, calls foreign code, sets `proved = False`, lists modules as `unproved` or adds an
  axiom.

A program of yours that uses the library needs its own build, and gets its own proof.

## What is not proved

| Question | What there is instead |
|:--|:--|
| Does the decoder give the pixels that the file holds? | The parts above are proved. The RIFF header, the bit reader, the Huffman codes, the reading of code lengths, the entropy-coded pixels, the copies and the color cache are Rust in Rattle's dialect with no contract. 3,000 streams are compared with `image-webp` 0.2.5 |
| Does the decoder refuse what `image-webp` refuses? | Tested on the same streams, a fifth of which are damaged: both refuse the same ones |
| Does the lossy decoder give the pixels that the file holds? | The arithmetic above is proved. The VP8 frame header, the loading of bytes into the boolean decoder, the segments, quantizers and filter parameters, the partitions, the trees of the modes and tokens with their contexts, dequantization in zigzag order, the borders of each macroblock, the order of the loop filter and the reading of the VP8X and ALPH chunks are Rust in Rattle's dialect with no contract. 4,000 streams in the quickstart, and 100,000 more, are compared with `image-webp` 0.2.5 with both upsamplings, a sixth of them damaged: none different |
| Does the encoder write a file that holds its pixels? | Tested: `image-webp` 0.2.5 reads back all 400 images that the tests write, and the benchmark's stream has the crate's length |
| Does `webp/src` ever panic? | Nothing proves that it doesn't. In the dialect a panic, such as an overflow, aborts the program, and that is safe. None happened in the tests |
| Is it fast? | [Benchmarks](README.md#benchmarks), and nothing is proved |
| Can a program run out of memory or stack? | Nothing. Either one ends the program, and the theorem allows that |

## What the proofs rest on

- **The definitions** in `webp_transform/specs`, `webp_codes/specs` and `webp_lossy/specs`, and
  [RFC 9649](https://www.rfc-editor.org/rfc/rfc9649) and [RFC 6386](https://www.rfc-editor.org/rfc/rfc6386) as they
  read them. Where `image-webp` differs from RFC 6386, as in the shifts of DC for chroma and its fixed-point color
  conversion, the definitions follow the crate.
- **The contracts.** A proof shows that the code does what they say, not that they say what you want.
- **AnTT**, which checks the proofs. It is new.
- **Rattle's front end**, which turns the source into the form that the proofs are about, with the desugaring of the
  Rust dialect that `webp/src` is written in. It isn't proved correct, and is known to compile some programs wrongly.
  Such a program still gets its proof, but of something other than what the source says. The tests run a program that
  was proved, so they would show a wrong result.
- **The definitions**: what that form means, the logic, and the contracts of the standard library.
- **The machine model**: an x86-64-v3 processor and Linux, as Rattle describes them.
- **The build**: Rattle's own executable, Bazel and its caches.

## Known problems

- Rattle is a research preview. Its authors list known holes, such as stale proof caches, and expect more.
- The proofs were checked with commit `3237c1496` of Rattle only, and on one kind of machine.

## Check it yourself

The [quickstart](README.md#quickstart) has the steps. Trust Bazel's exit status: `bazel build //...` ends with 0 only
if every proof was accepted. If any axiom was used, Rattle prints it and lists it in `NAME.verdict.axioms`. There
should be none.
