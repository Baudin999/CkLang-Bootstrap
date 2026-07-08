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

*(none — all three gaps are closed; see below.)*

## Closed

### 3. `intrinsic` body form — closed (2026-06-30)

A function body may be the reserved word `intrinsic`, spelled
`fn name(args) -> Ret = intrinsic`. It means "this fn's body is the floor, not
CkLang." One keyword covers both crossing flavors: a **Cranelift-op intrinsic**
(`Memory.ck`: `os_acquire` / `size_of` / `handle_at` / `load` / `store`) and a
**native-leaf foreign call** (`StdoutLog::info`, `Time::now`). It is greppable —
`grep intrinsic` over the stdlib enumerates the entire trusted floor surface,
which is the point of reserving a keyword rather than reusing the old
`{ intrinsic }` stray-identifier hack.

- **Keyword reservation.** `intrinsic` is a hard keyword (`ck_lex`), so it no
  longer lexes as an identifier. The body form is a dedicated `IntrinsicBody`
  CST node (the `=` plus the `intrinsic` keyword), parsed by
  `parse_intrinsic_body`. It is **distinct from a bodyless `fn`**: a bodyless
  `fn` (gap 1) carries no body at all and means *abstract declaration*;
  `= intrinsic` is a present-but-non-CkLang body. The two are separate CST
  shapes (`IntrinsicBody` vs neither-body) and stay separate meanings.
- **Where legal.** Module level only — exactly where a bodyless `fn` is legal
  (the parser's `allow_bodyless`). Inside `impl` / `actor` / `test` it is the
  existing **E0035** ("expected `{` to open function body"), the same path that
  rejects a missing body there.
- **Name resolution** resolves the signature and **skips the body** (it mirrors
  how a bodyless fn resolves — there is no CkLang to walk).
- **The target stays out of source.** The lowering target — the Cranelift op or
  a Rust floor symbol such as `ck_rt_write_stdout` — is a swappable bootstrap
  detail self-hosting will replace, so **no `.ck` source names it**. It lives in
  a closed, compiler-internal, by-qualified-name **registry**
  (`ck_resolve::intrinsics`), keyed by `Module::op`. The registry is *closed*
  (not user-extensible) per the closed-surfaces stance. An `intrinsic`-bodied
  fn whose qualified name is not in the registry is a hard error, the new
  **E0309** (resolution stage), anchored on the `intrinsic` keyword.
- **Registered ops (v0):** `Memory::{os_acquire, size_of, handle_at, load,
  store}`, `StdoutLog::{trace, debug, info, warn, error, fatal}`, `Time::now`,
  `Buffer::freeze`, `StringBuf::{freeze, encode_utf8}`, `Bytes::to_string`,
  `String::bytes`. **(Superseded 2026-07-08, A1/D1 of the floor-drift cascade:
  the `StdoutLog::{trace..fatal}` and `Time::now` rows were DELETED from
  `ck_resolve::intrinsics` — their live `.ck` sources are ordinary CkLang, never
  `= intrinsic`, so the rows were dead registry cruft. See `docs/stdlib.md` §2's
  retired-form ledger and `plan_floor_drift.md` A1.)**
- **Call lowering is *not* in this slice.** This slice is surface + resolution +
  the registry seam only. Mapping an `intrinsic` call to its floor symbol /
  Cranelift op (string-value lowering, the Rust floor write primitive) is left
  as a marked `todo:` at the lowering seam.
- **Source migrated + traps ratcheted.** `Memory.ck`, `Bytes.ck`, `String.ck`,
  `Buffer.ck` (`freeze`), `StringBuf.ck` (`freeze`, `encode_utf8`) moved from
  the bare-`intrinsic` placeholder to `= intrinsic`; `StdoutLog.ck`'s six ops
  moved from empty `Unit` blocks to `= intrinsic`. The retired E0301
  `intrinsic`-as-stray-identifier traps in `tests/corpus/stdlib/trap.md`
  (Memory ×5, Bytes, String, Buffer ×1, StringBuf ×2) were removed; the corpus
  closure reconciles clean both ways.
- **Fixtures:** `tests/parser/fn/intrinsic_body.cktest` (clean parse + CST
  shape), parser unit tests (`module_fn_intrinsic_body_parses`,
  `bodyless_fn_is_distinct_from_intrinsic`, `impl_method_intrinsic_body_emits_e0035`,
  `eq_without_intrinsic_emits_e0119`), and resolve unit tests
  (`registered_intrinsic_body_resolves_clean`, `unregistered_intrinsic_body_emits_e0309`).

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
