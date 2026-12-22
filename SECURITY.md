# Security

**Don't use this in production.** It is a research project, nobody has audited it, and only the newest commit on `main`
gets fixes.

## Report a bug

Please report security bugs [privately on GitHub](https://github.com/jiayaoqijia/image-webp-rattle/security/advisories/new),
and not in a public issue. Say which commit you used, and give the image or the code that shows the bug.

These count as security bugs:

- Undefined behaviour in a program that Rattle has verified, such as a read outside an array, whatever bytes it reads.
- A result that breaks a function's contract.
- A stream that makes the decoder loop without end, or take far more memory than its image needs.
- A contract that is proved but says the wrong thing or too little, or a proof that rests on an axiom.

These are known, so they need no report: the proofs say nothing about time, memory use or timing attacks, and a
program can end because it has no stack or heap left. A panic in the dialect code of `webp` aborts the program, which
is safe but is still a bug worth an ordinary issue.

Bugs in the compiler, the proof checker or the standard library belong to
[Rattle](https://github.com/anthropics/rattle).
