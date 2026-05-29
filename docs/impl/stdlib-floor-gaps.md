# Stdlib-floor gaps — what the parser/lowering still misses

Written 2026-05-29, building the floor-up stdlib corpus (`tests/corpus/stdlib/`,
commit `a216892`) on top of the merged type-declaration parsing + cktest trap
section. This note is the externalized worklist: every construct the floor
*wants* to express but the v0 parser/lowering does not yet accept, with a
reproduction fixture where the gap is a diagnostic.

Each diagnostic gap has a `# trap`-covered fixture under
[`tests/parser/gaps/`](../../tests/parser/gaps/). Those fixtures assert the
**current (wrong) behavior** — when a gap is closed, its fixture fails loudly
and must be updated or deleted. That is the ratchet
(`conformance.rs::untrapped_diagnostics_do_not_exceed_ratchet`).

## Open gaps

### 2. Record/struct literal in call-argument position — E0050 (+ E0036 cascade)

A record literal passed directly as a call argument is not recognized: the
parser sees `Name {` and reports `expected `)` to close argument list`, then
cascades into `expected `}` to close block`.

```
g(Oops { }, 1)                 // E0050 at the `{`, then E0036
```

- **Repro:** `tests/parser/gaps/record_literal_in_arg.cktest`
- **Blocks:** `Panic::raise(SomeError { … }, hint)` — raising a freshly-built
  error value, one of the most common shapes in the language. It is exactly
  why `Arena.reserve`'s OOM bound check is deferred (see `Arena.ck`).
- **Note:** the same `{`-after-path ambiguity Rust resolves positionally. A
  record literal *does* parse in `let`/trailing-expr position
  (`Roles.ck`, `todo/`); only argument position fails.
- **Likely fix direction:** allow record literals in argument position
  (the arg list is already parenthesized, so the `{` is unambiguous there),
  or require a parenthesized/`let`-bound form at call sites.

### 3. No `intrinsic` body form — design gap, not a diagnostic

The floor bottoms out at a handful of ops that lower 1:1 to Cranelift
instructions (`Memory.ck`: `os_acquire`/`size_of`/`handle_at`/`load`/`store`).
They have no CkLang body. `Memory.ck` currently fakes one with a bare
`{ intrinsic }`, which **parses only because `intrinsic` lexes as a stray
identifier** — there is no such construct in the grammar, name resolution, or
lowering.

- **No fixture:** this is a missing feature, not a parse error, so it has no
  `# trap` entry.
- **Needs:** a real spelling for "this fn's body is a backend intrinsic"
  (proposed: `intrinsic` as a reserved body form, greppable — `grep intrinsic`
  enumerates the entire trusted floor), plus the lowering rule that maps the
  call to a Cranelift op / OS call by the fn's signature.
- **Pairs with gap 1.**

## Closed

### Bodyless module-level `fn` (was gap 1) — closed

A module-level `fn` may now omit its `{ … }` body: a bodyless `fn` is an
**abstract declaration** (an intrinsic / operation signature), structurally the
signature-only shape a trait method already has. `parse_fn_decl` takes an
`allow_bodyless` flag — `true` at module level, `false` inside `impl` / `actor`
/ `test` blocks, where a body is still required (E0035). Name resolution already
treated the body as optional (`resolve_fn`), so a bodyless `FnDecl` resolves its
signature and skips the body.

```
fn arena_alloc() -> Int        // accepted: abstract signature
```

- **Regression fixture:** `tests/parser/fn/bodyless_module_fn.cktest` (clean
  parse) + `tests/parser/impl/*` E0035 coverage for the impl case.
- **Un-blocks:** intrinsic/operation signatures with no CkLang body — the
  `Buffer`/`StringBuf`/`Span`/`String` operation surfaces can be un-parked from
  their `DEFERRED` comment blocks. (`Memory.ck`'s `{ intrinsic }` placeholder is
  still a separate question — see gap 3.)

## Closed / un-blocked by the merge (`8b43d1d`)

- **`match` on a `Bool` scrutinee** with `true`/`false` arms — *parses clean*
  now. The earlier failure was gap 2 (a struct literal inside the arm)
  cascading into the match, not a match limitation.
- **Trait body fields** (`trait Error { hint: String, … }`) — now parse
  (merged `7ee09b2`, RecordField reuse). `Error.ck`'s `Error` trait can be
  un-deferred.
- **`newtype` / `type` lowering** into `ck_hir` — landed (`f4e54f2`).
- **`(N)` size-bound suffix retired** — size is a type-level argument
  (`List<Int, 12>`, `String<256>`), matching the floor corpus (`9e67719`).

## Deferred in the corpus, pending the above

- `Buffer` / `StringBuf` / `Span` / `String` / `Bytes` operation surfaces
  (gap 1).
- `Arena.reserve` OOM bound check (gap 2).
- `String` / `List` `slice` surface (the span fork — orthogonal design
  decision, see `docs/impl/memory-model/buffers-and-spans.md`).
