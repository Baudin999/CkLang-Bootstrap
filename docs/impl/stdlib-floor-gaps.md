# Stdlib-floor gaps — what the parser/lowering still misses

Written 2026-05-29, building the floor-up stdlib corpus (`tests/corpus/stdlib/`,
commit `a216892`) on top of the merged type-declaration parsing + cktest trap
section. This note is the externalized worklist: every construct the floor
*wants* to express but the v0 parser/lowering does not yet accept, with a
reproduction fixture where the gap is a diagnostic.

Each diagnostic gap had a `# trap`-covered fixture asserting the **current
(wrong) behavior** — when a gap closed, its fixture failed loudly and was
promoted to a positive regression fixture under the relevant `tests/parser/`
topic. The untrapped-diagnostic ratchet
(`conformance.rs::untrapped_diagnostics_do_not_exceed_ratchet`) is unchanged by
either closure: the gaps were trapped, contributing zero to it.

## Open gaps

*(none — both diagnostic gaps are closed; see below. Gap 3 remains a design
question, not a diagnostic.)*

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
- **Pairs with the bodyless-`fn` change (was gap 1, now closed):** a bodyless
  module `fn` already parses as an abstract signature, so `Memory.ck` can drop
  the `{ intrinsic }` placeholder once a real intrinsic-body spelling lands.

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
  parse) + `fn_decl.rs` unit tests `module_fn_may_be_bodyless` and
  `impl_method_missing_body_emits_e0035` (E0035 retained for `impl`).
- **Un-blocks:** intrinsic/operation signatures with no CkLang body — the
  `Buffer`/`StringBuf`/`Span`/`String` operation surfaces can be un-parked from
  their `DEFERRED` comment blocks. (`Memory.ck`'s `{ intrinsic }` placeholder is
  still a separate question — see gap 3.)

### Record literal in call-argument position (was gap 2) — closed

A record literal — including an **empty** one, `Oops { }` — passed directly as
a call argument is now recognized. The fix is a position-scoped
`no_record_literal` restriction (cf. Rust's `NO_STRUCT_LITERAL`): the postfix
`{`-as-record branch is suppressed only while parsing a control-flow *head*
(`if` / `while` / `for` / `match` condition / iterable / scrutinee) and is
cleared again the moment parsing descends into a delimited group
(`( … )`, `[ … ]`, an argument list, or a `{ … }` block body). `at_record_expr_start`
additionally recognizes the empty `{ }` shape. Non-empty record literals already
parsed in argument position; the empty form was the actual gap.

```
g(Oops { }, 1)                       // accepted: empty record argument
Panic::raise(SomeError { }, hint)    // the previously-blocked shape, now parses
```

- **Regression fixture:** `tests/parser/record/record_literal_in_arg.cktest`
  (clean parse) + new `record_expr.rs` unit tests covering empty records in
  arg/leading position and the empty control-flow-body non-regression cases.
- **Un-blocks:** `Panic::raise(SomeError { … }, hint)` and `Arena.reserve`'s OOM
  bound check.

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

## Deferred in the corpus — now un-blockable

The parser no longer blocks these; the corpus files still carry their
`DEFERRED` comment blocks and can be un-parked in a follow-up corpus pass:

- `Buffer` / `StringBuf` / `Span` / `String` / `Bytes` operation surfaces
  (was gap 1 — bodyless signatures now parse).
- `Arena.reserve` OOM bound check (was gap 2 — `Panic::raise(Err { }, hint)`
  now parses).
- `String` / `List` `slice` surface (the span fork — orthogonal design
  decision, see `docs/impl/memory-model/buffers-and-spans.md`).
