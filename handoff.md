# Handoff — CkLang root re-architecture (`wip_v2`)

Owner-requested transition document (2026-07-13, end of third session). Every
claim below was **machine-verified in the writing session** — gates run by the
orchestrator (never inherited from a sub-agent's self-report), kills
grep-proven, key diffs personally inspected. Judgment calls are marked as such.
`plan.md` is the sole order authority; this file is a witness, never a
blueprint. It is the ONLY sanctioned memory file (owner decision; no MEMORY.md,
no other state files — ever).

## State at stop

- Branch `wip_v2`; HEAD is this handoff commit, with `7db6f35` beneath it.
  Working tree **clean**. Session ended on owner stop-order ("stop after the
  task you are working on") — the fixture task was landed, **V4 was NOT
  dispatched**; nothing is in flight, nothing red.
- Gates at `7db6f35` (run by the orchestrator immediately before landing it):
  `cargo fmt --check` 0 · `cargo clippy --all-targets -- -D warnings` 0 ·
  `cargo test --workspace` exit 0 (146 test binaries; conformance goldens
  byte-identical + the new trapped fixtures; architecture 11/11; untrapped
  ratchet 112). The 3 stdout `test result: FAILED` lines are the documented
  in-container soft-assert corpora (`one_equals_two`, `strings_differ`) —
  trust the workspace exit code.
- `dead_code = "deny"` still OFF (`src/rust/Cargo.toml`, owner-sanctioned;
  closeout slice re-enables + sweeps).

## Commits this session (oldest first)

| commit | what |
|---|---|
| `3c8109d` | **values V3b** (same-name-by-arity): the resolver carries `newtype N<params>` + `type N = N<literal-args>` as the GENERIC arity law — shape-judged (self-referential single-segment target, all-literal args), TypeId-keyed, zero name-matching. Bare `N` lifts through the SAME `value_param_binding` path as explicit `N<64>` (true alias transparency, proven by the E0722 renderer printing `Name<64>` where source wrote bare `Name`). Count mismatch → NEW code **E0310** (registry row same commit); every other collision stays E0304; no recursion (the alias never enters scope as a second entry). Fixtures: `tests/types/param_same_name_{arity,bad_arity,duplicate}.cktest`. Additive, chartered; no arch-test (V3a precedent). Net production Rust ≈ +290. |
| `42581a5` | **docs(diagnostics)**: registry drift closed — rows for live-but-unregistered E0736–E0739, E0741, E0742 (written from measured emission sites); **E0740 recorded retired** (deleted by values V1, banned token, number never reused — the E0402 precedent). Found: E0739 + E0741 had NO golden anywhere (registry's own contract violated) — flagged in-doc, closed by `7db6f35`. |
| `149c1a4` | **values V3c** (newtype rep + composes surface): `newtype N<params> = (| name: T, … |) composes A, B` parses and resolves. Measured: rep-alone and rep-less-composes already parsed; the ONE parser gap was the composes clause AFTER the `=` tail (died E0013); the rep was parsed-but-dropped and composes-on-newtype never registered. ADD (all generic): parser accepts trailing composes (reuses `parse_composes_clause`, no new code); `tuple_labeled_components()`; `NewtypeDecl::rep()` (Some only when EVERY component is labeled — positional stays a plain alias target) + `composed_traits()`; ck_hir sparse `newtype_reps` table (TypeId → named FieldIds, deliberately separate from `record_fields`); `alloc_newtype` registers composes into the same table records/data use; `build_field_types` Newtype arm lifts rep components through the literally-same record-field path. R3 forced a verbatim `scope.rs` relocation out of ck_hir `lib.rs` (no cap raised). Fixtures: `newtype_rep_composes.cktest` (trapped; composes V3b's arity pair with the rep'd newtype), `newtype_rep_missing_trait.cktest` + `newtype_rep_bogus_component.cktest` (clean pins of the measured fail-soft silence — see decisions). Net production Rust ≈ +177 (~134 the verbatim relocation). |
| `7db6f35` | **test(diagnostics)**: the E0739/E0741 golden hole closed — `value_turbofish_unknown_type.cktest`, `logical_op_non_bool.cktest`, both trapped, ratchet unchanged at 112. Expected sections generated from real compiler output (new fixtures, not re-blessing). Observed, untouched: E0741's primary span is 2 bytes wide starting one column BEFORE the operand (debt #17). |

Earlier sessions: slices 1 (floor, `3b11f9d`) + 2 (primitives, `c049804`);
values V1 (`56a0604`), V2 (`a778b00`), V3a (`304244a`) — details in those
commit messages and the git history of this file.

## Decisions of note this session

**Owner mandates (2026-07-13, standing):**
- No laziness; no shortcuts. Temporary divergence is allowed ONLY as an owned,
  recorded item with a named owning slice that cleans it up.
- The end-goal is a WORKING COMPILER — keep converging on `plan.md`'s sequence.
- Keep the language clean of imported Rust idioms — no `??`, no borrowing, no
  lifetimes, no heap/GC-shaped thinking in any CkLang-facing decision.
- **Problematic corpus tests may be DELETED** rather than fought — each
  deletion needs a one-line reason in the slice's commit. Deleting a bad test
  is sanctioned; mutating a good golden to pass is not.
- **Model-ladder REVISION**: tier sub-agents by the JUDGMENT DENSITY of the
  brief, not by KILL ownership — the old "owns a KILL → never downgrade" rule
  is retired as wasteful, because the orchestrator (Fable) independently
  grep-proves every KILL and re-runs every gate anyway. A slice whose runbook
  closes every open question is an **Opus** dispatch even when it deletes
  Rust; Fable sub-agents only where the brief genuinely cannot be closed
  (measurement-first slices whose right action depends on what is found — and
  even those are first split measure-then-dispatch so the implementation runs
  on Opus under a closed brief). **V4 is therefore an Opus dispatch.** The
  revised ladder — Opus default, Fable-sub-agent exceptional, measure-then-
  dispatch, token-efficiency rules — is now written into
  `.claude/commands/orchestrate.md` (owner-requested amendment, 2026-07-13).

**V3b (within the law's own text; no lock touched):**
- Only **all-literal-args** aliases form the pair (the locked rule's own
  "literal-args" wording + plan_parameters §4's literal-only law).
  `type List = List<Int, 64>` (a type argument) is NOT the pair and stays
  E0304 — a deliberate extension if V4/the owner ever wants it.
- Order-independent within a file ("declared TOGETHER" doesn't dictate order);
  a pair split across `.ckh`/`.ck` works only newtype-in-header-first — no
  current corpus shape does this.
- `resolve_named_type` (a value parameter's declared type) does not apply
  arity defaults — revisit when parameter-type checking deepens.

**V3c (chartered divergence, pinned not papered):**
- Missing composed traits and unresolved type-position names are **uniformly
  silent fail-soft today** (record parity; `lookup_trait`'s documented
  later-slice diagnostic). The slice pinned that measured silence as CLEAN
  fixtures rather than inventing an E0311 — which would have forced V4's
  composes-trimming question onto the whole corpus early. Those two clean
  fixtures may legitimately change when the unknown-composed-trait diagnostic
  lands (traits slice) — re-specify them then, don't silently re-bless.

## The alloc reorder (owner-approved 2026-07-11; recorded in `1ec4b6d`)

Unchanged from last session: **execution order is values → function calls →
alloc** (measured: `Alloc.ck` needs record construction, cross-module
type-position resolution, and the two-word record value ABI). Details in
`plan.md`'s slice-3 entry and `slice_alloc.md` "Depends on".

## Next work (per `plan.md` — do NOT re-derive from anything else)

The **values slice** continues. Done: **V1, V2, V3a, V3b, V3c**. Remaining:

- **V4 — `String<N>` (leaf Step 5) + the base roster** (NEXT; not dispatched —
  owner stop-order 2026-07-13). **Opus dispatch** per the revised ladder; the
  brief must close every open question and carry stop-and-report triggers.
  KILL (debt #3): `Ty::String` / `Ty::EmptyString` variants
  (`ck_types/src/ty.rs`) + `builtin_ty`'s String/EmptyString rows in
  `ck_types/src/lift.rs` (V3a demoted them to a fallback; V4 deletes them
  outright once the live roster declares the names). String becomes ordinary
  `Ty::Nominal{String,[Value N]}` reusing the List bound machinery
  (`list_literal_nominal` / `ConstValue::Int`); `"hello"` → `String<8>` by the
  bucket; `""` → `EmptyString` (no open generic, coercion-only — §2a). Grow
  the live corpus `tests/corpus/stdlib/Types.ck` to the base roster (String
  newtype + the V3b same-name alias + `record EmptyString {}` + List/Map/Set
  decls) — V3c's rep + composes surface is now available for the declaration;
  `composes` clauses TRIMMED as owned honest divergence until the traits slice
  (Floor.ck precedent). Blast radius (leaf Step 5): `check_lit.rs:34`,
  `assignable.rs`, `render.rs`, ck_lower layout/arena string sizing. Old-model
  tests are deleted or rewritten to the settled model, never kept alive
  (corpus-test deletion is owner-sanctioned, one-line reason each). Lands
  `plan_parameters` §8.6's error-level name-keyed-arm arch-test, red-proven.
  The hardcoded String/List literal→type BINDINGS stay until the literals
  slice — only the Ty variants collapse. Needs V3b + V3c — **both landed**.
  This is a KILL slice: the orchestrator grep-proves the variants gone and
  the net Rust delta NEGATIVE before landing.

Then: **function calls** (slice 5 — `ValueRepr::Record` word-list ABI;
`slice_function_calls.md`), then **alloc** (slice 3 — `slice_alloc.md`, whose
KILL-list is ready: the `Memory.ck` rump, `ck_resolve/src/intrinsics.rs:27`,
the two `SyscallSpec` arms `ck_codegen/src/resolution.rs:119–128`, the two F2
`CONDEMNED_COMPOUNDS` Memory rows in
`ck_driver/tests/architecture/floor.rs:91–101`, and ~30 corpus
`Memory::os_acquire/os_release` call sites to rewire to `Alloc::*`), then
traits (6), operators (7), prelude/literals (8), closeout (9). Actors stay
DEFERRED (owner).

## Tracked-debt register (each entry has an owner; none may rot)

1. Three `== "Region"` string probes (`ck_driver/src/compile/fn_main.rs`,
   `state.rs`, `kernel.rs`) — one-word-ABI fallbacks; die with cross-module
   type-position resolution + the record ABI. Owners: module-system work +
   function-calls slice.
2. `Memory.ck` rump (2 condemned compounds) + their F2 allow-list rows —
   owner: alloc slice (sequenced AFTER function calls).
3. `Ty::String`/`Ty::EmptyString` variants + the `builtin_ty` name-match rows
   in `ck_types/src/lift.rs` (demoted to fallback by V3a) — owner: values V4.
4. `PRIMITIVE_TRAITS` row-less fallback in `coherence.rs::decide` — owner:
   traits slice.
5. The four literal-tie spellings (`"i64"`, `"f64"`, `"Bool"`, `"Char"`)
   confined to `ck_hir/src/leaf.rs` — owner: literals slice; P2 pins them out
   of every other crate.
6. `Marshal::OpenAt` String-path convenience — owner: prelude/String work.
7. `dead_code = "deny"` off — owner: closeout slice.
8. Alias transparency renders diagnostics with the leaf name (`i64` where the
   user wrote `Int`); scalar aliases are globally resolvable — owner:
   module-system work (visibility question).
9. `fn tick` commented in the live floor — actors phase (deferred; do not
   attempt).
10. Root `Types.ck` measured gaps: **E0013 CLOSED by V3c** (rep + trailing
    composes) and **the E0304 pair CLOSED by V3b** (bad arity is now E0310);
    the remaining gap is E0046 (impl-member surface) — owner: traits slice.
11. The value-field role of a lowercase parameter (`s.size` readable on every
    value) — measured NOT emergent; owner: traits slice (`Sized::size_of`,
    plan_parameters §6).
12. A literal in a TYPE slot (`List<4, 4>`) still absorbs silently to
    `Unknown` (reverse kind-mismatch of E0742) — owner: instantiation
    kind-checking, flagged for the traits slice.
13. **Named-tuple seal unenforced** (new, V3c-measured): a named tuple in
    impl-target position is silently accepted and silently registers no
    coherence row (no TypeId — de-facto sealed, unenforced). Owner: traits
    slice, with the impl-target lift diagnostics.
14. **Unknown-composed-trait diagnostic absent** (pre-existing, V3c-pinned):
    composes naming a missing trait is silent everywhere
    (`ck_types/src/fields.rs::lookup_trait` note). Owner: traits slice;
    interacts with V4's composes trimming. The V3c clean fixtures
    (`newtype_rep_missing_trait.cktest`, `newtype_rep_bogus_component.cktest`)
    pin today's silence and get re-specified when this lands.
15. **`Ty::Tuple` label erasure** (V3c-measured): in general type position
    `(| a: u8 |)` and `(| b: u8 |)` lift to the same `Ty::Tuple([u8])` — full
    §2a named-vs-unnamed distinctness at the `Ty` level is not modeled (the
    newtype REP, the chartered surface, IS stored named). Owner: traits slice
    alongside the seal (#13).
16. **Rep components referencing the newtype's own generics** lift to
    `Unknown` (`newtype Box<T> = (| val: T |)`) — the same documented
    empty-generic-map limitation record fields have. Owner: whichever slice
    generalizes record-field generics (function-calls/traits era).
17. **E0741 span oddity** (new, fixture-measured): the primary span is 2 bytes
    wide starting one column BEFORE the operand (includes the preceding
    space) — `require_bool_operand`'s span computation. Small fix; owner: any
    values-area slice that touches `check.rs` next (V4 may absorb it if it
    passes through; else literals).

## Operating mandates (owner-set)

- **Strict subtraction** per `plan_execution.md`; the orchestrator personally
  re-runs gates and grep-proves every KILL before landing. Never trust a
  sub-agent self-report. One slice per commit on `wip_v2`, never `master`.
- **Smaller sub-agents**: split along runbook seams. Failure blast radius is
  the reason.
- **Model ladder (revised 2026-07-13, see decisions)**: tier by the brief's
  judgment density — Fable only for genuinely open briefs; Opus for settled
  runbooks (V4); Sonnet mechanical; Haiku sweeps. The orchestrator itself
  always runs Fable.
- **2026-07-13 mandates**: no laziness; owned-and-cleaned divergence only;
  working compiler is the goal; no Rust idioms in the language; corpus-test
  deletion sanctioned with a reason.
- **Budget**: stop when context/token spend degrades efficiency; land the
  in-flight slice, update this handoff, never abandon a red middle.
- **Tuple discipline** (`CLAUDE.md` + `plan_values_02` §2a — carry VERBATIM in
  every sub-agent brief; known repeat-failure): `Tuple<u8, usize>` unnamed ·
  `(| position: u8, size: usize |)` named tuple, sealed, never usable in a
  trait · `(| 2, 3, 4 |)` the literal.
- **Arch-test harness**: `ck_driver/tests/architecture/` — F1/F2 (floor),
  P1/P2/P3 (primitives), V1/V2 (values, `values.rs`, shared
  `banned_token_violations` walker). Every KILL slice adds its error-level,
  red-proven rule and ratchets any allow-list it touched, same commit. Purely
  additive slices add none (no gate theater) — V3a/V3b/V3c precedent. **V4
  adds plan_parameters §8.6's name-keyed-arm rule.**

## Pickup checklist

```
git -C ~/Projects/CkLang log --oneline -3      # expect this handoff commit at HEAD, 7db6f35 beneath
cd ~/Projects/CkLang/src/rust
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test --workspace
# all exit 0 before dispatching anything
```
Then read `plan.md` → `plan_execution.md` → the V4 brief above (+ leaf
`plan_values_02.md` Step 5 and `plan_parameters.md` §8.6), run the V4
pre-check, and dispatch V4 **on Opus** with a fully-closed brief.
