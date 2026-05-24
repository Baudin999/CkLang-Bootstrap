# Corpus

Real, complete example applications — one file per app — written in the
**full intended CkLang**, as reference material we can read and talk about.

These are **not** parser fixtures, even though they live under `tests/`:

- No `# expected: tokens` / `# expected: cst` blocks, no golden output.
- Ignored by the `.cktest` conformance harness — it only ingests files
  ending in `.cktest`, and these are plain `.ck` source.
- They may use language the bootstrap parser doesn't cover yet (assignment,
  string `+`, `match` bodies, message sends). The point is to show what a
  real program *looks like*, not what the current slice can parse.

The bar for a corpus file is the opposite of a fixture's: every construct
must be **real and meaningful**. No invented primitives, no placeholder
mocks (`spawn() {}` that does nothing), no dangling helpers. If an operation
isn't in the design docs or stdlib, it doesn't go in.

Each file cites where its constructs come from so claims stay checkable.
