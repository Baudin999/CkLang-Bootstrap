# Conformance Tests

Shared `.cktest` fixtures runnable against any CkLang implementation. The
Rust v0 compiler in `../src/rust` is the first consumer; the future
self-hosted compiler in `../src/ck` will load the same files and must
produce byte-identical output.

The framework, fixture format, and long-term plan are documented in
`../docs/testing.md` (the historical
`docs/compiler-level-testing.md` was absorbed on 2026-08-13 and lives only
in git history). This README covers the slice-1 surface — what works today.

## Layout

| Directory | Topic of the fixtures inside |
|---|---|
| `lex/` | Lexer behavior — token kinds, spans, error recovery. |
| `parser/` | Parser behavior — CST/AST shape, grouped by topic. |
| `resolve/` | Name resolution and the effect-uniqueness pass. |
| `types/` | Type-checker fixtures. |
| `capability/` | The **capability matrix** — one cell per (law, position) of the back half (lowering / codegen / running). Not a front-end topic; see below. |
| `sizes_pin/` | The **sizes pin** (`plan_sizes.md` Stage 0) — `ckc sizes` / `ckc run --mem` / exit codes for every `corpus/` directory, frozen byte-for-byte. Not `.cktest` fixtures; see [`sizes_pin/README.md`](sizes_pin/README.md). |
| `corpus/` | Whole-program apps with the shared stdlib — inspected by the corpus harness (`ck_driver/tests/corpus.rs`), sized by `sizes_pin/`, frame-pinned by `frame_pin/`. |
| `corpus_test_run/` | Whole-program apps run end-to-end for exit-code truth. |
| `corpus_parked/` | Parked apps — each carries a reproduced parking reason pinned at a named commit; see [`corpus_parked/README.md`](corpus_parked/README.md). |
| `frame_pin/` | Frame-layout pins, one `.pin` per corpus app, reconciled by `ck_driver/tests/frame_reconcile.rs`. |

A fixture is a single `.cktest` file. Sub-directories group by topic; they
are not a syntax convention. The conformance harness recursively walks
this directory looking for `*.cktest` — **except** `capability/`, whose
fixtures belong to a different harness (`ck_driver/tests/capability.rs`).

## The capability matrix (`capability/`)

The four front-end topics observe the compiler through what the single-page
front end renders. The back half has no such surface: a program either
reaches the container or it does not. `capability/` fixtures declare that
**outcome** in a `# capability` block, and are reconciled by
`ck_driver/tests/capability.rs` against the real
compile → lower → codegen → link → run path with the stdlib closure
injected.

```
# page: /Main.ck

mod Main

record W { a: Int, b: Int }

fn main() -> Int {
  let mut w: W = W { a: 1, b: 40 };
  w.a with mut w.a + 1;
  w.a + w.b
}

# capability

runs: 42
```

The block holds one outcome line, in one of six forms — the places the
pipeline can stop:

| line | meaning |
|---|---|
| `typecheck: E0706, E0708` | the front end rejects it with exactly these codes (a multiset; order-independent) |
| `lower: WithMutTarget` | F1 rejects it with this `ck_lower::LowerError` variant |
| `monomorphize: NoInstantiation` | LC6 stamping rejects it with this `ck_driver::compile::MonoError` variant |
| `codegen: Unsupported` | F2 rejects it with this `ck_codegen::CodegenError` variant |
| `runs: 42` | it compiles, links, and exits with this code |
| `tests: 2 passed, 1 failed` | `ckc test` compiles, links, and runs the app's `test fn`s to this reconciled tally |

`monomorphize:` is the driver's own stage, between F1 and F2: the entry body is
lowered first, its transitive callees are then discovered and stamped, and only
the settled set reaches the backend. A generic `fn` reached with no manifest
instantiation is not a construct codegen cannot emit — it is a template nobody
asked to be stamped — so it gets its own word rather than being folded into
`codegen:`, which would make one word mean two stages.

and, optionally, one `entry:` line **before** it, choosing which command is
asked:

```
# capability

entry: test
lower: WithMutTarget
```

Rules:

- **Two axes: WHERE it is observed, and WHAT was observed.** `entry:` answers
  the first, the outcome form answers the second, and neither leaks into the
  other (owner ruling #26). Both observers report the real stage the compiler
  stopped at, so a test-entry cell that fails to compile fails with its own
  `lower:` / `codegen:` / `typecheck:` line. The outcome is always observed,
  never declared.

- **`entry: test` is the only admitted value.** `run` is the implicit default
  and is *not writable* — `entry: run`, or any other value, is a fixture parse
  error. Values are added when a real entry point needs one, never
  speculatively. A `tests:` outcome already implies the test entry (a per-test
  tally is observable nowhere else), so writing the line beside it is redundant
  and refused: one spelling per fact.

- **What the line is FOR.** `ckc run` ignores `test fn` bodies entirely, so
  before the selector existed every test-path boundary that stops *before*
  running was unpinnable — a `lower:` or `codegen:` declaration routed the cell
  to `ckc run`, where the body is inert and the cell would have recorded a
  vacuous `runs:`. The pair
  `a_test_body_that_does_not_lower_stops_the_test_entry` (`entry: test` →
  `lower: WithMutTarget`) and
  `a_test_body_that_does_not_lower_is_inert_on_the_run_path` (`runs: 42`)
  carries the byte-identical page and is the mechanism's proof: same source,
  two entries, two outcomes.

- **Variants, never prose.** A failure form names the error *variant*, so
  rewording a diagnostic cannot move a cell.
- **Authored, never blessed.** `CK_BLESS=1` round-trips a `# capability`
  block verbatim, exactly as it does a `# trap` block — bless can never
  silently re-declare what a cell does.
- **Strict in both directions.** A cell that starts *working* fails as
  loudly as one that breaks; the declaration is updated in the same commit
  as the change that moved it (ratchets only ratchet). The failure message
  names the direction and prints the exact replacement line.
- **Two tiers, chosen by the compiler.** A cell that stops before an object
  is assembled never touches Docker; only a cell that assembles goes on to
  run in the shared `ck-test` container, because only then is there an exit
  code to observe.
- A `capability/` fixture carries no `# expected:` snapshot and no `# trap`
  block: rendering it through the stdlib-less single-page front end would
  snapshot the absence of the stdlib, which says nothing about the cell.

## Fixture format (slice 1)

```
# page: /src/main.ck

foo + 42

# expected: tokens

/src/main.ck:
  [0..3]   Ident         "foo"
  [3..4]   Whitespace    " "
  [4..5]   Plus          "+"
  [5..6]   Whitespace    " "
  [6..8]   IntLit        "42"
  [8..9]   Newline       "\n"
  [9..9]   Eof

# expected: diagnostics

(none)
```

Sections:

- **`# page: <abs-path>`** introduces a virtual file. Everything between
  this directive and the next is the literal contents of that file.
  Multi-page fixtures simulate a small project.
- **`# expected: tokens`** is the byte-stable rendering of every page's
  lex output. The harness asserts this exactly.
- **`# expected: diagnostics`** is the byte-stable rendering of every
  page's diagnostics. `(none)` when there are no diagnostics.
- **`# trap`** — hand-authored diagnostic expectations, one per line as
  `E####: line, col` (1-based; column counts Unicode scalar values). The
  harness reconciles them against the actual diagnostics **strict-exhaustively**:
  every declared trap must fire and no diagnostic may go untrapped, in any
  order. Unlike `# expected: diagnostics` this block is authored, **never
  blessed** — bless round-trips it verbatim — so it states intent and survives
  unrelated byte-offset churn. It is the v0 interim of the locked
  `Testing::trap<Diagnostic>` model
  (`runtime-testing/T2`);
  the two surfaces coexist until T1/T2 land. Example:

  ```
  # trap

  E0015: 5, 1
  ```
- **`# tests`** — reserved by `../docs/testing.md`
  (recorded in the historical `compiler-level-testing.md`) for CkLang
  `test fn` declarations using `Testing::trap`. The v0 harness
  preserves a `# tests` block verbatim but does not evaluate it. Once the
  parser, name resolver, and effect resolver land, fixtures will
  gradually migrate from `# expected:` snapshots to structural traps
  inside `# tests`. The on-disk fixture format never breaks.

## Workflow

```sh
# 1. Write a fixture — only the # page: blocks.
$EDITOR tests/lex/my_thing.cktest

# 2. Generate the # expected: sections from the actual compiler output.
cd src/rust && CK_BLESS=1 cargo test --test conformance

# 3. Eyeball the generated sections in your fixture. If they match what
#    the language *should* produce, commit both the source and the
#    expected blocks together. Drift later fails the test loudly.
git add tests/lex/my_thing.cktest
```

After step 2 the harness regenerates every fixture's `# expected:` sections
in place. The result is idempotent — re-blessing a blessed file is a no-op.

## What slice 1 enforces

- Every fixture must contain at least one `# page:` block.
- Every fixture must contain both `# expected: tokens` and
  `# expected: diagnostics`. (Bless mode produces them automatically; if
  you remove them by hand the harness rejects the fixture.)
- Compared output is byte-exact. No fuzzy matching, no implicit
  whitespace normalisation beyond the canonical-body trimming the parser
  applies to every section.
- **Untrapped-diagnostic ratchet.** A diagnostic the suite emits that no
  `# trap` line claims counts as *untrapped*. The
  `untrapped_diagnostics_do_not_exceed_ratchet` test caps the suite-wide total
  at `MAX_UNTRAPPED_DIAGNOSTICS` (in `ck_driver/tests/conformance.rs`) and
  fails if the total is higher (a regression) **or lower** (the cap went stale —
  lower it). The cap only ratchets down; the target is 0, at which point every
  diagnostic in `tests/` is authored `# trap` intent. `tests/parser/record/` is
  already there. Add `# trap` coverage to a topic, then lower the cap in the
  same change.

## What slice 1 does *not* enforce yet

- The full `.cktest` contract from
  `../docs/testing.md`:
  `Testing::trap`, auto-DI'd compiler artifacts in `# tests` blocks,
  mutation testing, fuzz testing, static-metric validation. Each lands
  alongside the compiler stage it depends on.
- `# expected: cst`, `# expected: ast`, `# expected: resolved`,
  `# expected: typed`, etc. They land with the parser, resolver, type
  checker.
