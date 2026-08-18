# CkLang Bootstrap Compiler (Rust v0)

The Rust implementation of the CkLang compiler, runtime, and editor host.
This is the **bootstrap** compiler: it ships first, the self-hosted CkLang
compiler will live in [`../ck/`](../ck/) once the language is mature enough
to compile itself. Both implementations are obligated to produce byte-
identical output for every fixture under [`../../tests/`](../../tests/) —
that is the conformance contract between them.

Design used to live in a repo-root `docs/`. That directory exists in NEITHER
repo — it was deleted in `07a49fef` and never added to `~/Projects/CkLang`, and
is recoverable only from history at `07a49fef^` (repo `CLAUDE.md` §6). The
citations below name the design note a crate answers to; they are not links,
because there is nothing to link to.

## Layout

```
src/rust/
├── Cargo.toml          workspace manifest
├── clippy.toml         doc-valid-idents allow-list for CkLang-specific names
├── rust-toolchain.toml pinned toolchain (rustc 1.93 + rustfmt + clippy)
└── crates/
    ├── ck_span/        spans, file ids, byte positions
    ├── ck_lex/         lexer, tokens, SyntaxKind
    ├── ck_syntax/      CST nodes + AST projection         (stub)
    ├── ck_parser/      predictive recursive-descent parser (stub)
    ├── ck_resolve/     name resolution + effect uniqueness (stub)
    ├── ck_load/        module loader: filesystem abstraction
    ├── ck_types/       type checker                        (stub)
    ├── ck_effects/     effect graph + provider DI          (stub)
    ├── ck_hir/         post-resolve, post-desugar HIR      (stub)
    ├── ck_diag/        diagnostics + rendering
    ├── ck_db/          query database (salsa, later)       (stub)
    ├── ck_eval/        tree-walking interpreter            (stub)
    ├── ck_cktest/      .cktest fixture parser + render
    ├── ck_driver/      CLI orchestration; hosts arch + conformance tests
    └── ckc/            the `ck` binary (currently a no-op stub)
```

## Crate responsibilities

| Crate | What it owns | Design doc |
|---|---|---|
| `ck_span` | `FileId`, `BytePos`, `Span` + arithmetic (`join`, `cover`, `contains`, shrinks, length). Every CST/AST/HIR node and diagnostic carries a `Span`. | 02-lexer.md §Span |
| `ck_lex` | Hand-rolled, single-pass tokenizer. Produces `Token { kind, span }` and a separate diagnostic stream. Never fatally fails; invalid bytes become `SyntaxKind::Error`. | 02-lexer.md |
| `ck_syntax` | Lossless CST node types and the typed AST projection over the CST. | 03-parser.md |
| `ck_parser` | Predictive recursive-descent parser. Builds the CST, attaches recoverable error nodes; the AST view sits on top. | 03-parser.md |
| `ck_resolve` | Name resolution. Also hosts the project-global effect-uniqueness pass (E0501) that must run before per-module resolution, and (as it grows) the linker's pure-assembly module table + dependency graph. | 04-name-resolution.md |
| `ck_load` | Module loader. Owns the `FileSystem` abstraction (`MemFs` now; `DiskFs` with L1) the loader reads through, plus root/manifest discovery and `.ckh`/`.ck` pairing as those slices land. So resolution never touches `std::fs`. | module-system/ |
| `ck_types` | Type inference, constraint algebra, narrowing from `assert`, panic-payload propagation. | (05-type-system.md — blocked) |
| `ck_effects` | Effect graph construction, provider DI resolution, effect-row checking. | (06-effect-graph.md — blocked) |
| `ck_hir` | Post-resolution, post-desugar HIR. The shape the interpreter and codegen actually consume. | (lands with 04/05) |
| `ck_diag` | `Diagnostic`, `Severity`, `render`. Rendering is byte-stable and asserted by the `# expected: diagnostics` sections in fixtures under `tests/`. | (08-diagnostics.md — not yet scaffolded) |
| `ck_db` | Query database (salsa-style) orchestrating incremental computation; binds the front-end stages into a queryable, memoised library. Stub until front-end stages need it. | (deferred to its own doc) |
| `ck_eval` | Tree-walking interpreter. The actor scheduler, mailbox dispatch, and meta-event emission live here. v0 stops here; codegen is post-bootstrap. | (07-interpreter.md — blocked) |
| `ck_cktest` | `.cktest` fixture parser (`# page:` / `# expected:` / `# tests`), VFS construction, deterministic renderers, and the `render_blessed` round-trip used by bless mode. | compiler-level-testing.md |
| `ck_driver` | CLI orchestration and subcommand wiring. Hosts the workspace's architectural-rule tests (`tests/architecture.rs`) and the `.cktest` conformance harness (`tests/conformance.rs`) because it is the natural "knows about every crate" boundary. | — |
| `ckc` | The `ck` binary. Thin shell over `ck_driver`. | — |

## Building and testing

The toolchain is pinned by [`rust-toolchain.toml`](rust-toolchain.toml); the
correct rustc and components install automatically on first use.

```sh
cargo check --all-targets         # fastest sanity check
cargo clippy --all-targets -- -D warnings
cargo test                        # includes architectural-rule tests + golden fixtures
```

The conformance fixtures under [`../../tests/`](../../tests/) are read at
test time by the harness in [`crates/ck_driver/tests/`](crates/ck_driver/tests/).

## Quality gates

Two layers, both enforcing the same contract — CI is intentionally deferred
until more than one developer commits (01-front-end.md §Quality gates):

1. **Unit-test layer.** Architectural rules live as `#[test]`s in
   [`crates/ck_driver/tests/architecture.rs`](crates/ck_driver/tests/architecture.rs).
   Every error code is required to have at least one `.cktest` fixture
   under [`../../tests/`](../../tests/); the conformance harness in
   [`crates/ck_driver/tests/conformance.rs`](crates/ck_driver/tests/conformance.rs)
   walks the tree, runs the v0 pipeline, and asserts every fixture's
   `# expected:` sections byte-for-byte. `CK_BLESS=1 cargo test` rewrites
   the expected sections in place — see
   [`../../tests/README.md`](../../tests/README.md) for the workflow.
2. **The manual gate** — `scripts/test.sh`, invoked directly (CLAUDE.md §7: no
   CI, no git hooks; the `test-rotate.sh` wrapper is deleted, every leg
   computes the rotating CPU mask itself). It sequences three legs — the
   crates' unit tests and doctests, `tests/corpus_test_run`, and the
   capability matrix — and prints, on every run, the ~40 Rust test binaries it
   does NOT yet cover. `cargo fmt --check` and
   `cargo clippy --workspace --all-targets -- -D warnings` are not legs; run
   them separately.

`#![forbid(unsafe_code)]` at every crate root. `clippy::all` + `clippy::pedantic`
deny-listed workspace-wide via `[workspace.lints]` in
[`Cargo.toml`](Cargo.toml). Allow-list entries (per `#[allow]` site or via
[`clippy.toml`](clippy.toml)'s `doc-valid-idents`) carry a one-line written
justification.

Zero warnings, zero errors. A commit that lands with warnings has either
fixed the rule, deleted the rule, or added a justified allow-list entry in
the same change.

## Adding a new crate

Adding `ck_foo`:

1. Create `crates/ck_foo/Cargo.toml` and `crates/ck_foo/src/lib.rs`
   with `#![forbid(unsafe_code)]` and `[lints] workspace = true`.
2. Add `"crates/ck_foo"` to `[workspace] members` in [`Cargo.toml`](Cargo.toml).
3. Add `("ck_foo", &[...])` to `EXPECTED_GRAPH` in
   [`crates/ck_driver/tests/architecture.rs`](crates/ck_driver/tests/architecture.rs).
   The test will fail until step 2 and step 3 agree.
4. Update this README's crate table.
