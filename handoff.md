# Handoff — CkLang root re-architecture (`wip_v2`)

Owner-requested transition document (2026-07-11, second session). Every claim
below was **machine-verified in the writing session** — gates run by the
orchestrator (never inherited from a sub-agent's self-report), kills
grep-proven, key diffs personally inspected. Judgment calls are marked as such.
`plan.md` is the sole order authority; this file is a witness, never a
blueprint. It is the ONLY sanctioned memory file (owner decision; no MEMORY.md,
no other state files — ever).

## State at stop

- Branch `wip_v2`, last code commit `a778b00`. Working tree **clean**.
- Gates at `a778b00` (run, not inherited): `cargo fmt --check` 0 ·
  `cargo clippy --all-targets -- -D warnings` 0 · `cargo test --workspace`
  exit 0 (146 test binaries; conformance 493 fixtures byte-identical + corpus +
  architecture 11/11). Note: `cargo test` output contains a few
  `test result: FAILED` **lines** — these are the in-container CkLang test
  runner's own stdout from intentionally-failing soft-assert corpora, NOT Rust
  failures; trust the workspace exit code, which was verified 0 twice this
  session.
- `dead_code = "deny"` still OFF (`src/rust/Cargo.toml`, owner-sanctioned;
  closeout slice re-enables + sweeps).

## Commits this session (oldest first)

| commit | what |
|---|---|
| `1ec4b6d` | docs: alloc's **measured dependencies** recorded in `plan.md` + `slice_alloc.md` — see "the alloc reorder" below |
| `56a0604` | **values V1** (leaf Steps 3+4): `check_bit_literal_domain` + `e0740` diag + re-export + stale comments + old-model golden `bit_literal_out_of_range.cktest` **deleted**; `bucket(measure)` (next-power-of-two, floor 2) applied ONLY to the unannotated list-bound arm — annotated bound stays verbatim, E0715 unchanged; `[1,2,3]` is now `List<Int, 4>`. Arch-test **V1** (`v1_no_bit_domain_gate`), error-level, red-proven. Net production Rust **−43**. |
| `a778b00` | **values V2** (leaf Steps 1+2): pin channel **deleted** — `initializer_pins_to` + the `synth_let_stmt` scalar-pin branch, `lit_int_ty`/`lit_float_ty`, the Local-only `scalar_conversion_tags`/`lower_scalar_convert` pair (generalized INTO the one entry, not kept beside it), dead fallout `scalar::is_char_ty`. ADD: the one value-level `coerce(value, from, to)` in `ck_lower/src/lower/convert_lower.rs`; two surfaces (coercion turbofish; `let` slot via `types.locals`), NO fn-boundary row (§1a). `let x: u8 = 258` truly holds 2, corpus-proven end-to-end. 493 goldens byte-identical, zero re-blessed. Arch-test **V2** (`v2_no_pin_channel`), error-level, red-proven. Net production Rust **−31**; coercion paths 3 → 1. |

Slices 1 (floor) and 2 (primitives) landed last session (`3b11f9d`, `c049804`);
their details live in those commit messages. Slice 2's flagged +360 LOC
deviation stands as landed (owner did not object).

## V2 decisions of note (all within the leaf's own text; none touches a lock)

- The one surviving `check_block.rs` arm is the **empty former `[]`** under a
  `let` annotation — §2a *open-generic slot resolution*, explicitly "not a pin"
  (no self-type exists to override). Golden `empty_list_inferred.cktest` green
  unchanged. If the owner ever wants Step 1's "delete the whole branch" to the
  letter, that golden must first be re-specified to E0713 — owner call.
- `Bool` is **excluded** from int-literal coercion targets (the leaf enumerates
  "integer-repr scalars incl. `Char`/`bit`"; a digit is not a truth value).
- Two coercion *surfaces*, three lowering *producer sites* (`lower_ref_expr`,
  `lower_lit`, `lower_let_binder`) — HIR folds `e::T` onto the operand node, so
  the turbofish surface has two node kinds. Not a third surface.
- `Primitive::accepts_int_literal` was a ghost (died with slice 2); its lawful
  successor `scalar::accepts_int_literal` was reshaped, not deleted.

## The alloc reorder (owner-approved this session; recorded in `1ec4b6d`)

`slice_alloc.md` claimed alloc depends only on slice 1. **Machine-measured
ground truth contradicts it** — `Alloc.ck` as authored cannot compile today:

1. **No positional record construction**: `Region(a, b)` / `Arena(r, 0)` parse
   as calls; records are brace-only (`ExprKind::Record`), record-in-call-position
   is E0704 (`ck_types/src/check.rs`), and no corpus test uses the call form.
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

The **values slice** continues, split per the owner's smaller-sub-agents
mandate. Done: **V1, V2** (above). Remaining, in dispatch order, one fresh
sub-agent each with an orchestrator verification gate between:

- **V3a — const-params declaration grammar** (law: `plan_parameters.md`,
  entire file; locks §8.1–8.3 bind, §8.4–8.5 are GATED — literal-only args, no
  const-eval arithmetic, no coherence wildcards). Goal: `newtype String<size:
  Size>`, mixed `List<T, size: Size>`, `record Car<p: u8>`, `trait Sized<T,
  size: Size>` parse/resolve/typecheck; `String<5>` ≠ `String<8>` (invariant);
  ONE generic path, never a per-name arm. Value-field role (`s.size`) only if
  it falls out generically, else pending → traits slice (§6). MEASURE FIRST
  with probe fixtures (a prior measurement at `f87e94c` saw E0013/E0304/E0046
  on the root `Types.ck`; re-measure — V1/V2 may have moved things). Scope
  fences: do NOT touch the live corpus `Types.ck`; no `= (| … |)` reps, no
  `composes` on newtype, no same-name-by-arity — siblings own those.
  Expectedly net-ADDITIVE (sanctioned, like slice 1's parser work).
  **This slice was dispatched this session and cleanly ABORTED mid-measurement
  by owner stop-order** — no tracked file was touched; its 7 untracked probe
  fixtures were deleted. Re-dispatch fresh from this brief.
- **V3b — same-name-by-arity**: `type String = String<64>` legal BESIDE
  `newtype String<size: Size>`; bare `String` resolves to the alias,
  `String<N>` to the newtype — a LOCKED RULE (owner 2026-07-11, spelled in the
  root `Types.ck:106` comment): the resolver MUST carry the pair; that IS the
  rule, not a fixup. Needs V3a.
- **V3c — newtype rep + composes surface**: `newtype N<…> = (| name: T, … |)
  composes A, B` parses/resolves (the E0013 gap). The named-tuple rep is the
  §2a named tuple — sealed, never usable in a trait. `composes` naming traits
  that don't exist yet is handled at V4 by trimming (honest divergence), not by
  faking trait machinery here. Needs V3a.
- **V4 — `String<N>` (leaf Step 5) + the base roster**: KILL `Ty::String` /
  `Ty::EmptyString` (debt #3) — String becomes ordinary
  `Ty::Nominal{String,[Value N]}` reusing the List bound machinery
  (`list_literal_nominal` / `ConstValue::Int`); `"hello"` → `String<8>` by the
  bucket; `""` → `EmptyString` (no open generic, coercion-only surface — §2a);
  grow the live corpus `tests/corpus/stdlib/Types.ck` to the base roster
  (String newtype + alias + `record EmptyString {}` + List/Map/Set decls),
  `composes` clauses TRIMMED as owned honest divergence until the traits slice
  (Floor.ck-header precedent); blast radius: `check_lit.rs:34`, `assignable.rs`,
  `render.rs`, ck_lower layout/arena string sizing. Lands `plan_parameters`
  §8.6's name-keyed-arm arch-test. The hardcoded String/List literal→type
  BINDINGS stay until the literals slice (plan.md slice 8) — only the Ty
  variants collapse here. Needs V3a+V3b+V3c. Fable, owns a KILL.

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
   owner: alloc slice (now sequenced AFTER function calls).
3. `Ty::String`/`Ty::EmptyString` variants — owner: values V4 (noted at the
   declaration site).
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
    — owners: V3c, V3b, and the traits slice respectively (E0046 is impl
    blocks, first needed by Prelude/world-type impls).

## Operating mandates (owner-set; unchanged unless noted)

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
  red-proven rule and ratchets any allow-list it touched, same commit.

## Pickup checklist

```
git -C ~/Projects/CkLang log --oneline -4      # expect a778b00 (V2) at code HEAD
cd ~/Projects/CkLang/src/rust
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test --workspace
# all exit 0 before dispatching anything
```
Then read `plan.md` → `plan_execution.md` → `plan_parameters.md`, run the V3a
pre-check (dependency/locks/no-Rust-growth-beyond-generic-surface), and
dispatch V3a from the brief above.
