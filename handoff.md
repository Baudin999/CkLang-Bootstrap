# Handoff — CkLang root re-architecture (`wip_v2`)

Owner-requested transition document (2026-07-17, end of sixth session — the
evening "deliver traits" session, paused by owner mid-phase). Every claim below
was **machine-verified in the writing session** — gates run by the orchestrator
first-hand (never inherited from a sub-agent's self-report), kills grep-proven,
diffs applied and re-gated on the main tree before each landing. `plan.md` is
the sole order authority; this file is a witness, never a blueprint. It is the
ONLY sanctioned memory file (owner decision; no MEMORY.md, no other state files
— ever).

## PARALLEL INTRUSION — drag-race / let-mut session (2026-07-18, runs beside the traits session)

A second session ran **in parallel** with the traits/tuple work, owner-directed,
touching only the corpus, the driver's test registry, and the planning docs —
never the traits/tuple files. Machine-verified in that session:

- **`corpus/primes_actor_garage_bitwise` landed** (`6c54051` app + run gate,
  `40be04c` RUNTIME_TESTED entry): the bits=1 drag-race sibling — one bit per
  odd candidate, addressed via the floor's `band`/`bor`/`ishl`/`sshr` leaves
  called by name (operator sugar not landed; every generic leaf call carries
  the turbofish pin — synthesis cannot infer `T` from a typed arg mixed with a
  bare literal). Gate green end-to-end: 2,887 passes/5 s vs 2,718 for bits=8
  (~6% — far below the ~8× memory-traffic cut).
- **Root cause proven by disassembly** of the emitted `.o`: the count walk is
  12 memory ops/iteration, ONE genuine (the flag load) — the rest is
  scratch-Region cursor/accumulator round-trips plus the region-base stack
  reloads serving them, unremovable by Cranelift (opaque-pointer aliasing).
  The `while<N>` bound counter in the same loop rides a block param in a
  register (`add $0x1,%rax`) — the mechanism the fix needs already exists.
- **Investigation (validated):** the surface is already law — `let mut` +
  `with mut i + 1` (docs/syntax.md §Mutation, the named accumulator idiom);
  the gap is front-end only (parser `let` takes no `mut`; HIR `Let` has no
  flag; `lower_with_mut` is state-field-only, else `LowerError::WithMutTarget`;
  `construct.rs` defers the uniq check to M4). Codegen needs ~nothing: block
  params are generic (`bind_block_params`, `Jump{args}`).
- **The let-mut slice is dispatched** to a worktree agent (see plan.md
  §"Owner-directed intrusion slices"); protocol: orchestrator validates the
  worktree diff AND re-disassembles the bitwise `.o` before any merge to
  `wip_v2`. Until that merge lands, `let mut` does not parse on this branch.
- **Incident, resolved:** an orchestrator commit briefly swept the tuple
  session's *staged* files in (`e7a7d2d`); it was immediately `reset --soft`
  and re-committed as registry-only (`40be04c`) — the tuple work sits staged
  again, untouched, owned by its session.

## What this session became

Directive: "deliver traits." Delivered: the **opener fully closed** (all 4
handoff reds green — the suite is 100% green for the first time since the
alloc slice opened it), **T-0** (parser) and **T-1** (coherence arity key)
landed, and **one major scope discovery** that re-shaped the traits plan:
**impl method bodies have no pipeline at all** (parsed + coherence-keyed, but
never name-resolved, typechecked, lowered, or emitted; no corpus test contains
an `impl`; impl methods are never allocated a `FnId`). A new sub-slice
**T-1b (impl-body pipeline)** was inserted between T-1 and T-2, scouted
read-only, and its complete file-anchored runbook now lives in
**`slice_traits.md` §"T-1b runbook"** — next session's first dispatch is
closed-brief-ready. Landing Prelude without T-1b would have made every gate
green **vacuously** over 139 dead impls; refused.

## State at stop

- Branch `wip_v2`; HEAD is the session docs commit; beneath it `a4e997c`,
  `95ac85f`, `a7672ec`, `3640a83`. Working tree clean. Worktrees removed.
- Gates at close (orchestrator-run, exact): `cargo fmt --check` 0 ·
  `cargo clippy --all-targets -- -D warnings` 0 · architecture suite **14/14**
  · untrapped ratchet **102** (unchanged; nothing to tighten — no fixture
  churn) · `stdlib_type_clean` green ·
  `cargo test --workspace --no-fail-fast`: **156/156 binaries ok — ZERO red.**
  (Reading suite output: passing binaries PRINT the embedded CkLang harness's
  own "test result: FAILED. 1 passed; 1 failed" fixture lines
  (one_equals_two); count ONLY cargo's own summaries, which carry the full
  "0 ignored; 0 measured; 0 filtered out" suffix. This false-positive shape
  burned 20 minutes at session open.)
- `dead_code = "deny"` still OFF (owner-sanctioned; closeout slice).

## Commits this session (oldest first)

| commit | what |
|---|---|
| `3640a83` | **S-0 (opener)**: KILLED the fn_main.rs `== "Region"` type-name probe (debt #1: 3→2) — the root of silent frame-pointer persistence. **E0743** layout-derived refusal: `Floor::store/load::<T>` with multi-word T is a real error (test store_load_width.rs). Clock.ck/Scheduler.ck conform: Regions persist as two adjacent 1-word `usize` slots, reconstructed brace-only (ctx 64→72; clock stride 48→56). clock_tick + clock_coalesce GREEN. Debt #29 stone authored, honestly `#[ignore]`d (root in doc-comment). |
| `a7672ec` | **S-0b (opener complete)**: actor_state + scheduler_tick GREEN → **suite fully green**. No codegen change — driver-synthesized actor/kernel bodies now carry the same type facts (return types, record_layouts) a lowered body carries, so the existing generic flatten/repack handles the two-word Region; 1-word uses project `.offset` via ordinary record projection. Second latent root fixed en route: scheduler_lower's cycle→step desugar types `ctx` (was the "got 1, expected 2" verifier). Debt #1's two probes untouched (scope lock held). |
| `95ac85f` | **T-0 (parser)**: `= expr` bodies legal in impl/actor/test — ONE unified production; the impl-side E0035 restriction DIED; `= intrinsic` stays module-only (Floor.ck-only unchanged). Trait declarations stay signature-only (no-default-bodies lock; "impl/trait position" = when implementing). E0046/E0040 recovery: ONE diagnostic + resync (was per-token — debt #10 CLOSED). Prelude.ck parse: **240 → 12** errors. |
| `a4e997c` | **T-1 (coherence arity key)**: key widened `(TraitId, TypeId)` → `(TraitId, TypeArity[≤6])` (new `coherence_key.rs`; `[Option<TypeId>; 8]` bucket; E0744 above 6). Inputs derived STRUCTURALLY from trait method signatures (param-mentioned vars key; output-only R/To never). `Add<i8,i8,i8>` + `Add<i8,f32,f32>` register distinct rows (P4 fixed); same-inputs-different-R stays E0709. Generic positions wildcard at head-constructor depth. Operand pair threads through method_call (data-last). E0730 scoped: fires only for one-input-param (method-sugar) traits; `Op<A,B,R>` exempt (ruling §1a). Driver reordered: trait methods build before coherence. Locks held: one hash probe, no solver, impls-only population, static dispatch. |

Earlier sessions: floor (1), primitives (2), values V1–V4, function calls,
alloc (3) + lowering-completeness — see this file's git history.

## NEXT SESSION — ordered work

**1. T-1b — the impl-body pipeline** → runbook is **`slice_traits.md`
   §"T-1b runbook"** (scouted, file-anchored, dependency-ordered, ~200-300
   LoC; anchors at ~3640a83 — re-grep). One law: resolved MethodCall →
   `coherence.impl_of` → `(ImplId, method) → FnId` → ordinary direct Call
   (data-last). Codegen needs 0 LoC. Generic-impl mono (gap d) deferrable.
   The forbidden shortcut (name-matching dispatch in codegen) is pre-named.
   Add the first runtime impl corpus stone (e.g. impl Ord<Money>, x.lt(y)
   runs end-to-end) — none exists anywhere today.
**2. T-2 — land Prelude.ck + Types.ck (traits tier); DELETE
   `PRIMITIVE_TRAITS`** (debt #4) + the traits arch-rule (error-level,
   red-proven). SCOPE (orchestrator-derived, owner may override):
   - Types.ck lands its TRAITS TIER only (Sized/Collection, composes clauses,
     Option, Error roster). The world-types + Literal impls (Money/Color/Geo…)
     are plan.md slice 8 — do NOT land them here.
   - Prelude lands WITHOUT: the `Not` trait+impl (debt #31, keyword collision
     unruled) and the 2 heterogeneous delegating impls (debt #33, turbofish
     surface). Both stay authored in root Prelude.ck (soll).
   - Show/Concat/Convert/Pow: declarations only — never invent a body.
   - Stdlib auto-enumerates by read_dir (loader.rs:267-296) — no load.rs step.
**3. T-3 + the tuple/labels slice** (debts #11-#14, #23) — gated on NamedTuple
   (ruling 4) and the three owner answers below.
Then: turbofish slice (§1b, debt #25), operators (7), prelude/literals (8),
closeout. Actors deferred; handles (10) behind actors.

## Open owner questions (accumulated this session; none blocks T-1b)

1. **The `not` collision** (debt #31): `plan_traits` rosters `Not<T>` with
   method `not`; `not` is a hard lexer keyword (`ck_lex/keywords.rs:30`).
   Rename the method · make `not` contextual in name position · or drop the
   word-keyword. T-2 proceeds without `Not` until ruled.
2. E0726 correct-by-design confirmation (debt #30).
3. `Sized<String,size>` composes + `size` parameter = ONE field? (debt #11).
4. Debt #12's legal-value-param vs bare-literal distinction.

## Tracked-debt register (deltas from the fifth-session register; unchanged entries carry forward by number)

1. `== "Region"` probes: **3→2** (fn_main's DELETED by `3640a83`; remain:
   `state.rs:152`, `kernel.rs:177` — now precisely the one-word Region
   state-field story; module-system work).
10. ~~E0046 impl-member surface~~ — **CLOSED by T-0 (`95ac85f`).**
26. ~~store/load multi-word silent~~ — **CLOSED by S-0 (`3640a83`, E0743).**
27. ~~actor_state probe gap~~ — **CLOSED by S-0b (`a7672ec`)**; re-rooted en
    route: it was the synthesized-body type-facts gap, NOT `with mut`.
29. Alloc::read/write cross-module: coverage EXISTS (`alloc_rw_cross_module_run.rs`,
    `#[ignore]`d) — real fix is a per-stamp FS4 width map keyed
    (span, substitution): generic `Floor::load::<T>` reads the turbofish
    verbatim, so a generic body's T never resolves and all stamps alias one
    span. A cross-module-generic-width feature; un-ignore when it lands.
31. **NEW — `not` keyword collision** (owner question 1 above). Blocks the
    `Not` roster row only.
32. **NEW — TypeArity concrete-tag discrimination**: `Money<USD>` and
    `Money<EUR>` both key as `Money` (head-constructor depth; documented at
    `coherence_key.rs:48-51`). Two same-trait tag-distinct impls would
    E0709-collide today. Lands with the currency/Concat impls (world-types
    era, slice 8). Also noted there: a trait whose method NESTS its own param
    in a constructor diverges register-vs-lookup; no current trait does.
33. **NEW — heterogeneous delegating impls** (`Prelude.ck:101-102`,
    `= Add<f32,f32,f32>::add(a::f32, b)`): the bare-angle `Type<Args>::method`
    call surface + `a::f32` coercion letter form have no production —
    turbofish slice (§1b). T-2 lands without them.
34. **NEW — impl-body fixtures begin diagnosing when T-1b's typecheck lands**
    (any .cktest fixture with an erroneous impl body currently passes
    silently). Intended; expect fixture churn in T-1b, budget the ratchet.
All other entries (4–9, 11–25, 28, 30) carry forward unchanged.

## Operating mandates (owner-set; unchanged, plus this session's additions)

- Strict subtraction per `plan_execution.md`; orchestrator personally re-runs
  gates, grep-proves kills, applies worktree diffs to the main tree and
  re-gates there before every landing. One slice per commit on `wip_v2`.
- **Probe-first discipline held** (again decisive: it caught the 7-vs-4
  red-binary false positive, the impl-body void, and the `not` collision
  before any brief went out). Measure → closed brief → verify personally.
- Model ladder: orchestrator on Fable; Opus for implementation + judgment-dense
  scouting under closed briefs with stop-and-report triggers (fired correctly
  2× this session: actor rework, latent read/write — both legitimate);
  Sonnet for closed mechanical slices (T-0); Haiku for sweeps.
- Worktrees: create MANUALLY off `wip_v2` HEAD under `.worktrees/<name>`;
  disjoint-file slices MAY run concurrently (3 ran tonight: S-0b main tree +
  T-0 + T-1 worktrees; landings are serial, orchestrator-gated). Never
  `git checkout` to revert — Edit/sed-reverse; rule verbatim in briefs.
- Tuple discipline (carry VERBATIM in every brief): `Tuple<u8, usize>` unnamed ·
  `(| position: u8, size: usize |)` named tuple, sealed, never in a trait ·
  `(| 2, 3, 4 |)` the literal. Records are BRACE-ONLY (`Region { offset, size }`).
- Arch harness: `ck_driver/tests/architecture/` — 14 rules + stdlib_type_clean.
  Ratchet at **102** — ratchets ratchet. R3/R4 file caps respected (coherence
  split into coherence_key.rs, both under 815).

## Pickup checklist

```
git -C ~/Projects/CkLang log --oneline -5   # docs HEAD; a4e997c, 95ac85f, a7672ec, 3640a83 beneath
cd ~/Projects/CkLang/src/rust
cargo fmt --check && cargo clippy --all-targets -- -D warnings
cargo test --workspace --no-fail-fast       # EXPECT: 156/156 ok, ZERO red
```
Then read `plan.md` → `plan_execution.md` → this file → `slice_traits.md`
(the appendix AND the new T-1b runbook) → dispatch T-1b. Re-grep every anchor
— runbooks rot; the fifth session proved it four times, this one twice more.
