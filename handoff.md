# Handoff — CkLang root re-architecture (`wip_v2`)

Owner-requested transition document (2026-07-11). Every claim below was
**machine-verified in the writing session** — gates run by the orchestrator,
kills grep-proven, goldens diff-inspected. Where something is a judgment call,
it is marked as one. `plan.md` is the sole order authority; this file is a
witness, never a blueprint.

## State at stop

- Branch `wip_v2`, HEAD `c049804`. Working tree **clean**.
- Gates at HEAD (run, not inherited): `cargo fmt --check` 0 · `cargo clippy
  --all-targets -- -D warnings` 0 · `cargo test --workspace` exit 0 (146 test
  binaries, 0 failures; conformance 493 fixtures + corpus + architecture 9/9).
- `dead_code = "deny"` is still OFF (`src/rust/Cargo.toml:38`, owner-sanctioned;
  the closeout slice re-enables + sweeps).

## Commits this session (oldest first)

| commit | what |
|---|---|
| `f87e94c` | docs: tuple discipline into the soll (`plan_values_02.md` §2a + `CLAUDE.md` tripwire); deleted the old inverted-order handoff.md |
| `3b11f9d` | **slice 1 residual**: corpus `Floor.ck` synced to the root spec (all opcodes; `tick` commented, actors-phase); `Sys.ck/.ckh` deleted; `Memory.ck/.ckh` shrunk to the `os_acquire`/`os_release` rump (41 lines, allow-listed, owning slice: alloc); `is_registered_intrinsic` deleted; all `("Sys",…)`/`"handle_at"`/`"size_of"` name arms deleted; callers rewired `Memory::`/`Sys::` → `Floor::` across 11 stdlib units + 18 corpus apps; arch-tests **F1** (intrinsic.* confined to Floor.ck) + **F2** (closed 1:1 registry, self-policing allow-list) error-level, red-proven. Rust production **−87**. |
| `de5f449`+`8e1f4eb` | `/orchestrate` model ladder (owner mandate): Fable decides / Opus executes settled runbooks / Sonnet mechanical / Haiku sweeps; tie-break upward; KILL-list slices never downgrade. |
| `c049804` | **slice 2**: `Ty::Primitive` variant + `Primitive` enum + `primitive_from_name` + `ScalarTy` **deleted** (~115 arms folded to Nominal); `settle_leaf_reprs` pass + `ClifRepr::of_leaf` = the one `(float,size)→clif` law; alias transparency as one generic resolve law (`Int`/`Float`/`Size`/`usize` → their leaf TypeIds; Floor `usize` spellings restored); minimal corpus `Types.ck` (scalar aliases only — base of the values slice's unit); `impl Add<i8,…>` registers an ordinary coherence row (unit-proven); arch-tests **P1/P2/P3** error-level, red-proven. Rust production **+360** — see deviation note. |

## The one flagged deviation (judgment call, made by the orchestrator)

Slice 2 grew production Rust by +360 LOC despite a complete KILL. Rationale for
landing anyway: the scalar roster moved from a hardcoded Rust enum to **data
read off `Floor.ck` declarations**; the growth is generic settle/snapshot
plumbing, P2/P3 machine-forbid re-specialization, and downstream slices consume
it to delete more (see debt register). If the owner disagrees, revert `c049804`
cleanly — it is one commit.

## Next slice (per `plan.md` order — do NOT re-derive from anything else)

**Slice 3 — alloc** (`slice_alloc.md` + the session task list, tasks #3–#9):
`Alloc.ck` → corpus stdlib; rewire the remaining `Memory::os_acquire/os_release`
callers; delete the Memory rump + its two condemned registry entries + F2
allow-list rows (ratchet). Then values (#4), function calls (#5), traits (#6),
operators (#7), literals (#8), closeout (#9).

**Measured gaps for the coming slices** (ground truth from `ckc check` this
session, at `f87e94c` — re-verify before dispatching, slice 2 may have moved
some):
- `Alloc.ck` single-file: E0301 on `Region`/`Floor` — cross-module; test under
  the **closure** check, not single-file. Watch: `Region(a, b)` positional
  record construction; dot-form `Floor.mmap` (authored soll) vs `Floor::mmap`
  (what resolves today) — resolve from the docs, surface if genuinely ambiguous.
- Root `Types.ck`: E0013 (`= (| … |) composes`), E0304 (same-name-by-arity
  `String`), E0046 (impl-member surface) — values slice.
- `Prelude.ck`: E0035 — `= expr` method bodies inside `impl` blocks don't parse
  (top-level `= expr` does) — traits slice.
- `Operators.ck`: `operator` decl is entirely new surface — operators slice.
- `LiteralDSL.ck`: E0040 (trait `const` members), E0086 (top-level `const`
  without `;`) — literals slice.

## Tracked-debt register (each entry has an owner; none may rot)

1. Three `== "Region"` string probes: `ck_driver/src/compile/fn_main.rs`,
   `state.rs`, `kernel.rs` — blocked on cross-module type-position resolution /
   record ABI; owners: module-system work + function-calls slice. Documented at
   each site.
2. `Memory.ck` rump (2 compound intrinsics) + their F2 allow-list rows — owner:
   alloc slice (#3).
3. `Ty::String`/`Ty::EmptyString` variants — owner: values slice (#4); noted at
   the declaration site.
4. `PRIMITIVE_TRAITS` row-less fallback in `coherence.rs::decide` — owner:
   traits slice (#6).
5. The four literal-tie spellings (`"i64"`, `"f64"`, `"Bool"`, `"Char"`)
   confined to `ck_hir/src/leaf.rs` — owner: literals slice (#8); P2 pins them
   out of every other crate.
6. `Marshal::OpenAt` String-path convenience — owner: prelude/String work.
7. `dead_code = "deny"` off — owner: closeout slice (#9).
8. Alias transparency renders diagnostics with the leaf name (`i64` where the
   user wrote `Int`) — 24 goldens re-blessed render-only (every `# trap` line
   byte-identical, diff-verified). Also: a scalar alias declared in any module
   is globally resolvable (registry is project-global) — semantically inert;
   the module-system work may want to own the visibility question.
9. `fn tick` stays commented in the live floor — actors phase (deferred by
   owner; do not attempt).

## Operating mandates for the next session (owner-set, this session)

- **Strict subtraction** per `plan_execution.md`; the orchestrator personally
  re-runs gates and grep-proves every KILL before landing. Never trust the
  sub-agent's self-report.
- **Smaller sub-agents**: split slices along their runbook seams instead of
  bundling. Concretely: the values slice (#4) is four features wearing one name
  (const-params grammar; same-name-by-arity; alias-to-named-tuple + `composes`;
  coercion surfaces) — dispatch them as separate agents with an orchestrator
  gate between each. Failure blast radius, not verification effort, is the
  reason.
- **Model ladder** (now codified in `.claude/commands/orchestrate.md`): Fable
  for judgment/KILL-decisions, Opus for settled-runbook implementation, Sonnet
  for fully-specified mechanical work, Haiku for sweeps; tie-break upward.
- **Budget**: stop when context or token spend degrades efficiency; land the
  in-flight slice, update this handoff, never abandon a red middle.
- **Tuple discipline** (owner, 2026-07-11; now in `CLAUDE.md` + `plan_values_02`
  §2a): `Tuple<u8, usize>` unnamed · `(| position: u8, size: usize |)` named
  tuple, sealed, never usable in a trait · `(| 2, 3, 4 |)` the literal. Sub-agent
  briefs must carry this verbatim — it is a known repeat-failure.
- This handoff exists by explicit owner request and is the ONLY sanctioned
  memory file. Keep it factual and verified; the previous handoff was deleted
  for asserting an inverted slice order without evidence.

## Pickup checklist

```
git -C ~/Projects/CkLang log --oneline -5        # expect c049804 at HEAD
cd ~/Projects/CkLang/src/rust
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test --workspace
# all exit 0 before dispatching anything
```
Then read `plan.md` → `plan_execution.md` → `slice_alloc.md`, run the slice-3
pre-check (dependency/locks/no-Rust-growth), and dispatch.
