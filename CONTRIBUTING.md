# Contributing

Issues and pull requests are welcome. For a large change, please open an issue first.

For a security problem, see [SECURITY.md](SECURITY.md) instead.

## Setting up

The build and the proofs need Rattle on x86-64 Linux. The [quickstart](README.md#quickstart) says how to get it. To
write new test streams you also need Rust, for the crate that this one is compared with.

## What a change needs

1. `bazel build //...` ends with exit status 0. It checks every proof, and nothing else gives a verdict.
   `bazel run //webp_transform:webp_transform.dev` and the same for the other proved libraries are faster, and list the goals that
   are still open.
2. The [quickstart](README.md#quickstart)'s commands pass, which compare the results with those of the Rust crate in
   both directions.
3. There are no axioms, no `unproved`, no `proved = False`, and no contract that promises less than before.
4. New behaviour comes with a test, and with a contract where it lives in one of the proved libraries.

Read the contract of each function that you change as a caller would. If it got weaker, say so and why. The
[skill](skills/image-webp-rattle/SKILL.md) in this repository and [Rattle's
own](https://github.com/anthropics/rattle/tree/3237c1496bb7566637d2bacf51c67d8c984d4e56/skills) help if you work with
an AI model.

There is no CI, because checking the proofs needs a large machine. Please say in the pull request which commands you
ran. If you can't run the build, say so, and a maintainer will.

## Code

- Arithmetic on the format's fields and pixels belongs in `webp_transform` or `webp_codes`, with a contract. `webp`
  itself is Rust in Rattle's dialect: it is proved free of undefined behaviour, and only tested beyond that.
  Moving a part of it into a proved library is the most useful kind of change.
- No new dependencies, and no `unsafe`.
- A contract speaks of the definitions in a library's `specs`, and of the WebP lossless specification, not of how the code
  loops.
- Where the behaviour differs from the Rust crate's on purpose, the [README](README.md#how-it-differs) says so.

## Commits and pull requests

- Start a commit's subject with the part that it changes, such as `filter: unfilter in place`.
- One change per pull request. A bug fix comes with a test that fails without it.

## License

Your contribution will be under the [GNU General Public License, version 3](LICENSE), like the rest. Start each new
source file with the two lines that the others have. If you take code from elsewhere, say so in the file, and add its
license to `licenses` and its source to [THIRD_PARTY.md](THIRD_PARTY.md).
