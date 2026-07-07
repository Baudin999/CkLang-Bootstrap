# Front-End Overview

> **⚠ SUPERSEDED IN PART (post-FS8).** Written in the `ck_rt` era. `ck_rt` (the Rust runtime library) was **deleted at FS8**: there is **zero Rust in the binary** — the floor is CkLang stdlib units (`Supervisor.ck`, `Meta.ck`, `Arena.ck`, …) lowered to a freestanding Alpine ELF, and **Rust is only the compiler**. The pipeline ends at Cranelift → object → linked ELF; the `ck_eval` tree-walker is retired. Read any "the floor library is `ck_rt`", "links against `ck_rt`", `ck_rt_*`-as-live-floor, or "tree-walking interpreter" below as the CkLang floor over raw syscalls / the Cranelift backend. Current model: [runtime.md](../runtime.md) §"Bootstrap reality vs. destination" and [bootstrap.md](../bootstrap.md).

This is the umbrella doc for everything from source text to a name-resolved, type-checked HIR. Per-stage detail lives in numbered sibling docs (02-lexer, 03-parser, 04-name-resolution, type-system/, 06-effect-graph, 07-interpreter, 08-diagnostics).

## Scope

The front-end is the read-and-understand half of the compiler: it takes `.ck` source files and produces a fully-resolved, fully-typed HIR ready for the tree-walking interpreter (v0) or codegen (later). It does not execute code, schedule actors, or interact with the runtime.

## Host language

Rust, until self-hosting. The decision and the lineage live in [../editor.md](../editor.md) and [README.md](README.md#implementation); not repeated here.

`#![forbid(unsafe_code)]` at every crate root. v0 has no need for `unsafe`; if a later pass does, it gets a dedicated allow-list entry with a written justification per the project-wide quality rules ([../principles.md#quality-rules-non-negotiable](../principles.md#quality-rules-non-negotiable)).

## Pipeline

```
.ck source files
       │
       ▼
   Lexer                (02-lexer.md)
       │ tokens with spans
       ▼
   Parser               (03-parser.md)
       │ lossless CST
       ▼
   AST projection       (typed view over the CST)
       │
       ▼
 Loader + Linker        (module-system/README.md; module table + dependency graph)
       │ linked module set
       ▼
 Effect-Uniqueness      (front-loaded, project-global; emits E0501)
       │
       ▼
 Name Resolution        (04-name-resolution.md)
       │ resolved HIR
       ▼
 Type Checker           (type-system/README.md)
       │ typed HIR + returned-error (`or`) surface
       ▼
 Effect / DI Graph      (06-effect-graph.md)
       │
       ▼
  Floor IR             (ck_lower)
       │
       ▼
  Cranelift → object   (ck_codegen)
       │
       ▼
  Linked freestanding Alpine ELF   ← the compiled binary is the only engine
```

Single-pass parser (no backtracking). Multi-pass analysis: each of name resolution, type checking, effect-graph wiring gets its own walk over the tree. The effect-uniqueness pass runs *before* per-module resolution because it is project-global (see [resolution/README.md](resolution/README.md#the-effect-uniqueness-pass)). The loader/linker runs before both, assembling the module table and dependency graph the analysis passes resolve against (see [module-system/README.md](module-system/README.md)).

## Architectural rules

- **Compiler is a library first, CLI second.** Every stage exposes a queryable API; the CLI, the bundled editor, and the LSP all consume the same library. Stage outputs are memoized (salsa-style) so editing one file doesn't re-run the whole pipeline. See [../editor.md#the-compiler-as-a-library--and-as-an-effect](../editor.md#the-compiler-as-a-library--and-as-an-effect).
- **CST is lossless.** Every token, every trivia (whitespace, comment, newline) is preserved in the syntax tree. The AST is a typed view over the CST. Required for the canonical formatter and editor refactor support.
- **No phase ever fails fatally.** Lex produces error tokens; parse produces error nodes; resolution produces unresolved markers; type-check produces type-error placeholders. Diagnostics accumulate; the user always sees the most complete picture compatible with the input.
- **Spans flow through every stage.** Every CST node, AST node, HIR node, and diagnostic carries a `Span` (see [02-lexer.md#span](02-lexer.md#span)). Span is the user's bridge from "the compiler said this" to "this is the offending source."
- **Source is UTF-8.** Files that fail UTF-8 validation are diagnosed at file-read time; no transcoding.
- **Errors are a public contract.** Each error code is registered and has at least one golden test pinning its rendering. Wording, code, and span-format are part of the surface the AI and human both rely on.

## Workspace layout

Boundaries align with pipeline stages so each crate has one job. The repo splits implementations and shared assets at the top level: `src/rust/` for the Rust v0 bootstrap compiler, future `src/ck/` for the self-hosted compiler, and a shared top-level `tests/` directory of conformance fixtures runnable against either implementation.

```
CkLang/
├── docs/                                design + impl docs (you are here)
├── src/
│   ├── rust/                            Rust v0 bootstrap compiler
│   │   ├── Cargo.toml                   (workspace)
│   │   └── crates/
│   │       ├── ck_span/                 spans, file id, byte positions
│   │       ├── ck_lex/                  lexer, tokens, SyntaxKind enum
│   │       ├── ck_syntax/               CST nodes, AST projection
│   │       ├── ck_parser/               parser (predictive recursive descent)
│   │       ├── ck_resolve/              name resolution + effect-uniqueness pass
│   │       ├── ck_types/                type checker (inference, constraints, narrowing)
│   │       ├── ck_effects/              effect graph, provider DI resolution
│   │       ├── ck_hir/                  HIR (post-resolve, post-desugar)
│   │       ├── ck_diag/                 diagnostic types, rendering, error code registry
│   │       ├── ck_db/                   query database (salsa); orchestrates incremental computation
│   │       ├── ck_lower/                HIR → Floor IR lowering pass
│   │       ├── ck_codegen/              Floor IR → Cranelift IR → object emit
│   │       ├── ck_wire/                 meta-stream wire format
│   │       ├── ck_load/                 container/binary load + run
│   │       ├── ck_driver/               CLI orchestration; subcommand wiring
│   │       └── ckc/                     the `ck` binary
│   └── ck/                              (later) self-hosted compiler in CkLang
├── tests/                               shared conformance suite — runnable against either impl
│   ├── lex/                             per-stage fixtures (.ck source + expected output)
│   ├── parse/
│   ├── resolve/
│   └── diag/                            golden diagnostic fixtures
├── stdlib/                              CkLang stdlib (.ck files; consumed by either impl)
└── editor/                              editor's .ck source files (consumed by either impl)
```

Two test layers, distinct on purpose:

- **Per-crate Rust unit tests** stay inside each crate (`src/rust/crates/ck_lex/tests/`). They exercise internal data structures and host-language invariants that only make sense for the Rust impl.
- **Shared conformance fixtures** live under top-level `tests/`. They are `.ck` source files with sibling `.expected` files asserting token streams, parse trees, rendered diagnostics, and (later) runtime output. Both implementations are obligated to produce byte-identical output for every fixture; that is the conformance contract between them.

Salsa is the standing choice for incremental query orchestration (rust-analyzer uses it; the model fits the editor's needs). Confirmation deferred until `ck_db` is the next thing being built.

## Quality gates

Two layers (CI deferred until the project takes contributors), both enforcing the same contract, per [../principles.md#quality-rules-non-negotiable](../principles.md#quality-rules-non-negotiable):

- **Lint as error.** `clippy::all` + `clippy::pedantic` with `-D warnings`. Allow-list entries (per `#[allow]` site) require a one-line written reason in code.
- **Architectural rules as `#[test]`s.** Forbidden inter-crate imports, max cycle length in the crate graph, max function length, max file length — each is a unit test that fails on regression. Thresholds ratchet on every improving change in the same commit; no ratchet, no fix.
- **Diagnostics as golden tests.** Every error code has at least one fixture under `tests/diag/`; the rendering is asserted byte-for-byte.
- **Pre-commit hook** runs `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` from `src/rust/`.

CI is intentionally deferred. Pre-commit + unit tests is the v0 enforcement boundary. CI lands when more than one developer commits.

### What "zero warnings" means (locked)

**Zero warnings means zero warnings, on every gate, every commit.** "Green" is the conjunction — not a single command — of all four checks below. A commit that lands fails this rule unless *every* one is clean:

1. **Compilation.** `cargo build --workspace` finishes with no warnings, no errors. A `warning:` line in the build output is a failed gate, not a deferred TODO.
2. **`cargo test --workspace`.** Every test passes (0 failed); the suite emits no warning lines from the compiler either.
3. **`cargo clippy --workspace --all-targets -- -D warnings`.** Lint as error. The `--all-targets` flag is non-negotiable: a lint that fires only in `#[test]` code is still a real lint. `-D warnings` is what turns clippy into a gate; a green clippy without it is meaningless.
4. **The actor-based integration tests.** The corpus apps under `tests/corpus/` (`assertions/`, `greeter/`, `todo/`, `route/`, …) drive the executor end-to-end through `ck_driver`'s `run_test` / corpus harness — actors spawn, behaviors evaluate, asserts and traps reconcile against the meta-event stream. These are conformance for the **runtime** the same way `tests/parser/*.cktest` are for the front-end: a green Rust suite with broken corpus apps is not green.

"Passed `cargo test`" is not "green" — clippy can still be red, the corpus can still be broken. A reported finish must say all four. If even one is not run, that is the missing-evidence case: say so, do not call the commit green.

The corresponding obligations on a commit that has a violation:
- **Fix it.** First option for every kind of warning.
- **Allow-list with reason.** `#[allow(lint_name)]` at the narrowest possible site, with a one-line comment justifying the exemption.
- **Delete the rule.** If the rule is wrong, remove it from the workspace config in the same commit, with a commit message that explains the decision.

Never: lower a `-D warnings` to a warning; mute a corpus test; report green while skipping a gate. These are the migration-state behaviors [../principles.md#quality-rules-non-negotiable](../principles.md#quality-rules-non-negotiable) forbids as a steady state.

## What's blocked

Detailed designs for stages 03 onward depend on locking the following items in [open questions](../open-questions.md):

| Stage | Doc | Blocked by |
|---|---|---|
| Parser | 03-parser.md | #4 (impl syntax), #8 (HTTP route templating); `actor`/`task` shape gated on #1 |
| Name resolution | 04-name-resolution.md | — (open items in body, none gate the scaffold) |
| Type system | [type-system/](type-system/README.md) | — (linear types dropped; forks locked 2026-05-27 — scaffolded) |
| Effect graph | 06-effect-graph.md | #3 (Async), #7 (standard effect contracts) |
| Interpreter | 07-interpreter.md | #1 (actor kinds), #3 |

This doc (01), 02-lexer.md, 03-parser.md, 04-name-resolution.md, and 08-diagnostics.md are unblocked enough to move ahead on.
