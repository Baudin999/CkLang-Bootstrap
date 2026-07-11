# Handoff — CkLang root re-architecture (`wip_v2`)

Owner-requested transition document (2026-07-11, end of second session). Every
claim below was **machine-verified in the writing session** — gates run by the
orchestrator (never inherited from a sub-agent's self-report), kills
grep-proven, key diffs personally inspected. Judgment calls are marked as such.
`plan.md` is the sole order authority; this file is a witness, never a
blueprint. It is the ONLY sanctioned memory file (owner decision; no MEMORY.md,
no other state files — ever).

## State at stop

- Branch `wip_v2`, HEAD `304244a`. Working tree **clean**.
- Gates at `304244a` (run by the orchestrator immediately before landing it):
  `cargo fmt --check` 0 · `cargo clippy --all-targets -- -D warnings` 0 ·
  `cargo test --workspace` exit 0 (146 test binaries; conformance 493 fixtures
  byte-identical + 6 new trapped param fixtures + corpus + architecture 11/11).
  Note: `cargo test` stdout contains a few `test result: FAILED` **lines** —
  the in-container CkLang test runner's own output from intentionally-failing
  soft-assert corpora, NOT Rust failures; trust the workspace exit code.
- `dead_code = "deny"` still OFF (`src/rust/Cargo.toml`, owner-sanctioned;
  closeout slice re-enables + sweeps).
- A **V3b sub-agent was dispatched and cleanly stopped mid-measurement by
  owner stop-order** — it touched NOTHING (tree verified clean). Re-dispatch
  fresh from the V3b brief below.

## Commits this session (oldest first)

| commit | what |
|---|---|
| `1ec4b6d` | docs: alloc's **measured dependencies** recorded in `plan.md` + `slice_alloc.md` — see "the alloc reorder" below |
| `56a0604` | **values V1** (leaf Steps 3+4): `check_bit_literal_domain` + `e0740` diag + re-export + stale comments + old-model golden **deleted**; `bucket(measure)` (next-power-of-two, floor 2) on the unannotated list-bound arm ONLY — annotated bound verbatim, E0715 unchanged; `[1,2,3]` is now `List<Int, 4>`. Arch-test **V1** (`v1_no_bit_domain_gate`), error-level, red-proven. Net production Rust **−43**. |
| `a778b00` | **values V2** (leaf Steps 1+2): pin channel **deleted** — `initializer_pins_to` + the `synth_let_stmt` scalar-pin branch, `lit_int_ty`/`lit_float_ty`, the Local-only convert pair (generalized INTO the one entry, not kept beside it), dead fallout `scalar::is_char_ty`. ADD: the one value-level `coerce(value, from, to)` in `ck_lower/src/lower/convert_lower.rs`; two surfaces (coercion turbofish; `let` slot via `types.locals`), NO fn-boundary row (§1a). `let x: u8 = 258` truly holds 2, corpus-proven. 493 goldens byte-identical. Arch-test **V2** (`v2_no_pin_channel`), error-level, red-proven. Net production Rust **−31**; coercion paths 3 → 1. |
| `39edbfb` | docs: interim handoff (superseded by this one) |
| `304244a` | **values V3a** (const-params declaration surface, `plan_parameters.md` §0–§3/§8.1–8.3): measurement-first — parser + resolver already carried the full lowercase-parameter surface; typeck already enforced invariant identity (E0722). Two real gaps closed generically: **(1) declaration-beats-fallback** in `ck_types/src/lift.rs` — `well_known_or_builtin` split into the scalar registry (first, alias transparency) and `builtin_ty` (`String`/`EmptyString`/`Unit`/`Nothing`) demoted to a FALLBACK after module scope, so `newtype String<size: Size>` names the declared type; **(2) the literal-only law as diagnostic E0742** — one whole-tree walk `ck_types/src/param_args.rs::check_value_param_args` pairing arg slots against `ParamKind`, no type name matched, hooked into both drivers. Net-additive (+181/−38, sanctioned declaration surface). 6 new trapped fixtures (`tests/types/param_*.cktest`). No arch-test (kills nothing; §8.6's rule lands with V4). |

Slices 1 (floor) and 2 (primitives) landed the FIRST session (`3b11f9d`,
`c049804`); details live in those commit messages. Slice 2's flagged +360 LOC
deviation stands as landed (owner did not object).

## Decisions of note this session (all within the laws' own text; no lock touched)

- **V2**: the one surviving `check_block.rs` arm is the **empty former `[]`**
  under a `let` annotation — §2a *open-generic slot resolution*, explicitly
  "not a pin" (no self-type exists to override). Golden
  `empty_list_inferred.cktest` green unchanged. If the owner ever wants Step
  1's "delete the whole branch" to the letter, that golden must first be
  re-specified to E0713 — owner call.
- **V2**: `Bool` is **excluded** from int-literal coercion targets (the leaf
  enumerates "integer-repr scalars incl. `Char`/`bit`").
- **V2**: two coercion *surfaces*, three lowering *producer sites*
  (`lower_ref_expr`, `lower_lit`, `lower_let_binder`) — HIR folds `e::T` onto
  the operand node. Not a third surface.
- **V3a**: the value-field role (`s.size` readable on every value,
  plan_parameters §0 role 2) is **NOT emergent** from existing field access
  (clean E0718, measured) — landed the type-level role only; the field-read is
  pending, owner: **traits slice** (`Sized::size_of`, plan_parameters §6).
- **V3a**: declared-in-scope now wins over the residual `Ty`-level builtins
  generically; the `builtin_ty` name-match survives as pre-existing debt owned
  by V4 (noted at the site, `ck_types/src/lift.rs`).

## The alloc reorder (owner-approved this session; recorded in `1ec4b6d`)

`slice_alloc.md` claimed alloc depends only on slice 1. **Machine-measured
ground truth contradicts it** — `Alloc.ck` as authored cannot compile today:

1. **No positional record construction**: `Region(a, b)` / `Arena(r, 0)` parse
   as calls; records are brace-only (`ExprKind::Record`), record-in-call-position
   is E0704, and no corpus test uses the call form.
2. **No cross-module type-position resolution**: `Region` (declared
   `Floor.ckh:39`) lifts to `Ty::Unknown` in any other module → E0301.
3. **No two-word record value ABI**: a `Region` today is ONE machine word (the
   raw mmap address — `ck_codegen/src/user_fn.rs` `abi_types`,
   `resolution.rs:121`); `Floor::handle_at` ignores its `.ck` body and emits
   `iadd` over the raw call-site words; `.size` has no runtime word. A real
   `{offset, size}` record is currently a one-word FRAME POINTER to a 2-word
   frame — incompatible with the address-word ABI the floor, the syscall
   marshalling, and the three `== "Region"` probes assume. This is the
   function-calls slice's named gap (`ValueRepr::Record` word list).

Also measured: dot-form `Floor.mmap` does NOT resolve (only `Floor::mmap`; the
corpus copy may carry `::` as an owned honest divergence, Floor.ck-header
precedent); a new file in `tests/corpus/stdlib/` is auto-discovered (directory
walk, no registration); `record Arena` (Alloc.ck) vs `mod Arena` (Arena.ck) do
not collide today but become ambiguous when cross-module type resolution lands.

**Execution order is therefore: values → function calls → alloc.** `plan.md`'s
slice list is unchanged in subject/numbering; the order amendment is written
into the slice-3 entry and `slice_alloc.md` "Depends on".

## Next work (per `plan.md` — do NOT re-derive from anything else)

The **values slice** continues. Done: **V1, V2, V3a** (above). Remaining, in
dispatch order, one fresh sub-agent each with an orchestrator verification
gate between:

- **V3b — same-name-by-arity** (NEXT; a prior dispatch was cleanly aborted
  having touched nothing). The LOCKED RULE (owner 2026-07-11, spelled in the
  authored root `Types.ck` ~lines 105–113): `newtype String<size: Size>` and
  `type String = String<64>` are declared TOGETHER; the name resolves BY ARITY
  — bare `String` → the alias (and by alias transparency it IS `String<64>`,
  same TypeId+args); `String<N>` → the parameterized newtype. "The resolver
  MUST carry the pair; that IS the rule, not a fixup." Implement as the
  GENERIC arity law (any `type N = N<literal-args>` beside `newtype N<params>`),
  never String-keyed. Measure first (an old measurement saw E0304 — re-probe
  with a NON-builtin name like `Name` to stay off the builtin fallback path).
  Bad-arity alias = clean error; genuine same-arity duplicate stays an error;
  no recursion (arity disambiguates). Fences: don't touch live corpus
  `Types.ck`; no newtype reps/`composes` (V3c); no `Ty::String` collapse (V4).
- **V3c — newtype rep + composes surface**: `newtype N<…> = (| name: T, … |)
  composes A, B` parses/resolves (the old E0013 gap). The named-tuple rep is
  the §2a named tuple — sealed, never usable in a trait. `composes` naming
  traits that don't exist yet is handled at V4 by trimming (honest
  divergence), not by faking trait machinery here. Needs V3a (landed).
- **V4 — `String<N>` (leaf Step 5) + the base roster**: KILL `Ty::String` /
  `Ty::EmptyString` (debt #3) — String becomes ordinary
  `Ty::Nominal{String,[Value N]}` reusing the List bound machinery
  (`list_literal_nominal` / `ConstValue::Int`); `"hello"` → `String<8>` by the
  bucket; `""` → `EmptyString` (no open generic, coercion-only surface — §2a);
  V3a already demoted the builtins to a fallback — V4 deletes `builtin_ty`'s
  String/EmptyString rows outright once the live roster declares them; grow
  the live corpus `tests/corpus/stdlib/Types.ck` to the base roster (String
  newtype + alias + `record EmptyString {}` + List/Map/Set decls), `composes`
  clauses TRIMMED as owned honest divergence until the traits slice (Floor.ck
  precedent); blast radius: `check_lit.rs:34`, `assignable.rs`, `render.rs`,
  ck_lower layout/arena string sizing. Lands `plan_parameters` §8.6's
  name-keyed-arm arch-test. The hardcoded String/List literal→type BINDINGS
  stay until the literals slice — only the Ty variants collapse here. Needs
  V3b+V3c. Fable, owns a KILL.

Then: **function calls** (slice 5 — `ValueRepr::Record` word-list ABI;
`slice_function_calls.md`), then **alloc** (slice 3 — `slice_alloc.md`, whose
KILL-list is ready: the `Memory.ck` rump, `ck_resolve/src/intrinsics.rs:27`,
the two `SyscallSpec` arms `ck_codegen/src/resolution.rs:119–128`, the two F2
`CONDEMNED_COMPOUNDS` Memory rows in
`ck_driver/tests/architecture/floor.rs:91–101`, and ~30 corpus
`Memory::os_acquire/os_release` call sites across Arena/Mailbox/Time/Meta/
Clock/Supervisor to rewire to `Alloc::*`), then traits (6), operators (7),
literals (8), closeout (9). Actors stay DEFERRED (owner).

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
10. Root `Types.ck` measured gaps E0013 / E0304 / E0046 (impl-member surface)
    — owners: V3c, V3b, and the traits slice respectively. (V3a re-measured
    the param-decl half: those forms now largely pre-existed; E0304 for the
    same-name pair is V3b's to re-verify.)
11. The value-field role of a lowercase parameter (`s.size` readable on every
    value) — measured NOT emergent; owner: traits slice (`Sized::size_of`,
    plan_parameters §6).
12. A literal in a TYPE slot (`List<4, 4>`) still absorbs silently to
    `Unknown` (reverse kind-mismatch of E0742) — owner: instantiation
    kind-checking, flagged for the traits slice.

## Operating mandates (owner-set; unchanged)

- **Strict subtraction** per `plan_execution.md`; the orchestrator personally
  re-runs gates and grep-proves every KILL before landing. Never trust a
  sub-agent self-report. One slice per commit on `wip_v2`, never `master`.
- **Smaller sub-agents**: split along runbook seams (V1/V2/V3a/V3b/V3c/V4 is
  the mandated values split). Failure blast radius is the reason.
- **Model ladder** (`.claude/commands/orchestrate.md`): Fable for
  judgment/KILL-decisions, Opus for settled-runbook implementation, Sonnet
  mechanical, Haiku sweeps; tie-break upward.
- **Budget**: stop when context/token spend degrades efficiency; land the
  in-flight slice, update this handoff, never abandon a red middle.
- **Tuple discipline** (`CLAUDE.md` + `plan_values_02` §2a — carry VERBATIM in
  every sub-agent brief; known repeat-failure): `Tuple<u8, usize>` unnamed ·
  `(| position: u8, size: usize |)` named tuple, sealed, never usable in a
  trait · `(| 2, 3, 4 |)` the literal.
- **Arch-test harness**: `ck_driver/tests/architecture/` — F1/F2 (floor),
  P1/P2/P3 (primitives), V1/V2 (values, in `values.rs`, shared
  `banned_token_violations` walker). Every KILL slice adds its error-level,
  red-proven rule and ratchets any allow-list it touched, same commit. Purely
  additive slices add none (no gate theater) — V3a set the precedent, stated
  in its commit.

## Pickup checklist

```
git -C ~/Projects/CkLang log --oneline -3      # expect 304244a (V3a) at HEAD
cd ~/Projects/CkLang/src/rust
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test --workspace
# all exit 0 before dispatching anything
```
Then read `plan.md` → `plan_execution.md` → the V3b brief above (+ the locked
rule in root `Types.ck` ~105–113), run the V3b pre-check, and dispatch V3b.
