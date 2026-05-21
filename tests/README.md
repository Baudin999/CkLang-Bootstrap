# Conformance Tests

Shared `.ck` fixtures runnable against any CkLang implementation. The Rust
v0 compiler in `../src/rust` is the first consumer; the future self-hosted
compiler in `../src/ck` will run the same files and must produce byte-
identical output.

## Layout

| Directory | Contents |
|---|---|
| `lex/` | Lexer fixtures: `.ck` source + expected token stream. |
| `parse/` | Parser fixtures: `.ck` source + expected CST/AST shape. |
| `resolve/` | Resolver fixtures: `.ck` source + expected resolution result. |
| `diag/` | Diagnostic golden fixtures: `.ck` source + expected rendered diagnostics. |

Each fixture is a pair: `<name>.ck` and `<name>.expected`. The harness reads
the source, runs the relevant pipeline stage, and asserts the rendered
output matches the expected file byte-for-byte.

## Adding a fixture

1. Write `tests/<dir>/<name>.ck`.
2. Run the test once with `CK_BLESS=1` (when blessing support lands) or hand-
   author the `<name>.expected` file. Verify by eye that the captured output
   is what the language should produce for the input.
3. Commit both files.

A change in the rendered output should always be a deliberate edit to the
golden file in the same commit as the change that produced it.
