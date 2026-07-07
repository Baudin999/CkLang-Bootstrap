# Implementation

> **⚠ SUPERSEDED IN PART (post-FS8).** Written in the `ck_rt` era. `ck_rt` (the Rust runtime library) was **deleted at FS8**: there is **zero Rust in the binary** — the floor is CkLang stdlib units (`Supervisor.ck`, `Meta.ck`, `Arena.ck`, …) lowered to a freestanding Alpine ELF, and **Rust is only the compiler**. The pipeline ends at Cranelift → object → linked ELF; the `ck_eval` tree-walker is retired. Read any "the floor library is `ck_rt`", "links against `ck_rt`", `ck_rt_*`-as-live-floor, or "tree-walking interpreter" below as the CkLang floor over raw syscalls / the Cranelift backend. Current model: [runtime.md](../runtime.md) §"Bootstrap reality vs. destination" and [bootstrap.md](../bootstrap.md).

These docs describe how the CkLang compiler, runtime, and editor are built. Companion to the language design in [../](../) — design comes first, implementation downstream.

Locked architectural decisions so far (from prior design conversations, not yet expanded into their own docs here):

- **Host language**: Rust for v0, until self-hosting.
- **Tree representation**: lossless CST + derived AST. rust-analyzer / Roslyn shape.
- **Pipeline**: source → lexer → parser → CST → AST → HIR (name-resolved, desugared) → type-checked HIR + effect graph → Floor IR (ck_lower) → Cranelift (ck_codegen) → object → linked freestanding Alpine ELF.
- **Single-pass parser, multi-pass validation.** The parser produces a CST in one forward pass over the token stream — no speculative parses, no re-walks, no backpatching beyond local lookahead. Validation (name resolution, the front-loaded effect-uniqueness pass, trait coherence, type-check, effect-row checking) is necessarily multi-pass: each requires the full module graph. The split is the compile-speed-respecting architecture commitment that the [Go-speed-as-north-star](../principles.md#the-hard-tradeoff) aspiration cashes out as at the front-end level: we accept the multi-pass cost where the language forces it, refuse it where not. Grammar additions that would require the parser to backtrack are rejected at the design level, not papered over in the implementation.
- **Compiler is a library first, CLI second.** Editor, LSP, and CLI are clients of the same library. Query-based, incremental (salsa-style). See [../editor.md#the-compiler-as-a-library-and-as-an-effect](../editor.md#the-compiler-as-a-library--and-as-an-effect).
- **Editor + runtime lineage**: Delphi + Erlang Observer + Erlang/BEAM + rr/Pernosco. Not Smalltalk. See [../editor.md](../editor.md).

## Status

Scaffolds are allowed to capture what's locked and mark what's open; **implementation begins only once the relevant design has landed**. The rule (from `feedback-design-before-implementation` user memory): a scaffolded impl doc may not commit to a language-design question that hasn't been resolved in `../`. If it would have to, the doc stops and points at the open item.

For the per-slice index — which slices have landed, which are pending, which are blocked, and the impl + design docs each touches — see **[slices.md](slices.md)**. The table below tracks impl *documents*; `slices.md` tracks the *work units* that build the compiler one cascade step at a time.

## Planned documents

| # | Doc | Status | Scope | Blocked by |
|---|---|---|---|---|
| 01 | [front-end.md](01-front-end.md) | scaffolded | Pipeline overview, host language, workspace layout, build system, quality gates | — |
| 02 | [lexer.md](02-lexer.md) | scaffolded | Tokens, `Span` with arithmetic, trivia, error tokens, lexer modes | minor — path-pattern mode if item 8 lifts routes language-level |
| 03 | [parser.md](03-parser.md) | scaffolded | Predictive recursive descent, CST production, error recovery, AST projection, lookahead rules, sync sets | partial — `impl` / `actor` / route productions ship as placeholders until items 1, 4, 8 land |
| L | [module-system/](module-system/README.md) | scaffolded | Module **loader** (root + manifest, discovery, `.ckh`/`.ck` pairing) + **linker** (project-global module table, dependency graph + cycles); reads between the parser and the front-loaded effect-uniqueness pass (N2, which builds the effect table) | package *acquisition* deferred (links local paths); manifest schema to confirm |
| 04 | [name-resolution.md](04-name-resolution.md) → [resolution/](resolution/README.md) | scaffolded | Overview + the N1–N5 slice cascade: scopes, module paths, the front-loaded effect-uniqueness pass (E0501), forward references, method-call sugar | — (open items remain in body but none gate the scaffold) |
| 05 | [type-system/](type-system/README.md) | scaffolded | The type checker — **manifest typing, not Hindley-Milner**: every type is written somewhere in the syntax. The `Ty` IR + assignability relation, single-mode synthesis walk, `where`-predicate checking / coherence / method-sugar, construction + `with`-projection checking, exhaustive `match` + flow narrowing, the returned-error (`or`-surface) check. Sliced TY1–TY8, design locked 2026-05-27, synthesis-only lock 2026-05-28 | — (linear types dropped; the four load-bearing forks — no subtyping, trap-on-overflow, closed existentials, synthesis-only inference — are locked) |
| 06 | effect-graph.md | blocked | Provider DI resolution, project-global effect uniqueness, effect-row checking | items 3 (Async), 7 (standard effect contracts) |
| 07 | [runtime/](runtime/README.md) | scaffolded | The executor that feeds the test harness, built test-runner-first: tree-walk eval → mocked effects → native leaf → the floor → upcalls | items 1, 3 gate the floor slices (R8+); the executor slices are gated only on front-end co-evolution |
| MM | [memory-model/](memory-model/README.md) | scaffolded | The substrate the whole pipeline stands on: arenas (no GC), reference capabilities, buffers/spans, deterministic + observable allocation. Cross-cutting — its slices co-land with the type checker and the runtime floor, not as one stage | partial — arena core co-lands with runtime R8; capabilities/spans/determinism are proposals feeding the ownership-model pass (items 6, 9) |
| RT | [runtime-testing/](runtime-testing/README.md) | scaffolded | The **test runner**: the harness that drives `.cktest` fixtures and corpus apps through the front-end + executor + allocator, auto-DI's artifacts and effect mocks, reconciles `Testing::trap`, harvests soft asserts, and inspects runtime/memory invariants off the meta stream. The harness side of the [compiler-level-testing](../compiler-level-testing.md) contract; cross-cutting — its slices (T1–T8) co-land with the runtime (R*) and memory (M*) slices they observe | partial — snapshot harness shipped; `# tests` evaluation gated on R1; runtime/memory inspection on R8 + M-slices |
| 08 | [diagnostics.md](08-diagnostics.md) | scaffolded | Error code registry + the locked stage-block code scheme; span rendering, "did you mean", suggestion mining planned | — |
| 09 | hot-reload.md | blocked | Module-level swap, safe points, state migration, supervisor-aware reload | items 1, 6 |
| 10 | replay.md | blocked | Recording providers, trace format, deterministic scheduling, divergence reports | item 7 |
| 11 | editor-shell.md | blocked | egui as `Render` provider, source-editor widget, panel composition, the canonical editor's `.ck` sources | requires 01–08 |
| 12 | lsp.md | blocked | LSP server as a thin adapter over the compiler library | requires 01–08 |

Numbering reflects intended reading order, not implementation order. The list is not closed — entries will be added or merged as the design lands. The lettered entry (**L**) is the module loader/linker, inserted in reading order between the parser (03) and name resolution (04) without renumbering the existing front-end docs.

## How docs in this directory should be written

- Match the style of design docs in `../`: framing first, then constraints, then tables / code. Tense is declarative ("the lexer produces…"), not imperative ("we should…").
- Cross-reference design docs liberally; do not restate design decisions, point to them.
- Where an implementation choice is forced by a design rule, name the rule and link it.
- Where an implementation choice is *not* forced (purely a build decision), state the choice and a one-line rationale.
- Never let an implementation doc commit to a language-design question that hasn't been locked elsewhere. If the question hasn't been locked, the impl doc waits.
