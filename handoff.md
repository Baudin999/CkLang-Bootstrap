# Handoff — CkLang root re-architecture (`wip_v2`)

Owner-requested transition document (2026-07-18, end of seventh session — the
"finish traits" session, stopped on owner instruction after the S7 landing).
Every claim below was **machine-verified in the writing session** — gates run by
the orchestrator first-hand (never inherited from a sub-agent's self-report),
kills grep-proven, the one cross-slice seam probe-proven before landing.
`plan.md` is the sole order authority; this file is a witness, never a
blueprint. It is the ONLY sanctioned memory file (owner decision; no MEMORY.md,
no other state files — ever).

## PARALLEL INTRUSION — drag-race / let-mut session (2026-07-18, runs beside this one; testimony carried forward, still LIVE)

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
  `wip_v2`. **Until that merge lands, `let mut` does not parse on this
  branch.** [Traits-session note: still un-merged at this handoff's writing —
  whoever picks up next must expect that landing to interleave.]
- **First dispatch STOPPED by owner; mechanism re-ruled (2026-07-18):** the
  first agent implemented mut locals as Cranelift `Variable`s
  (`ck_codegen/src/mut_local.rs`, `use_var` hooks) — a lowering decision
  living in codegen — and the orchestrator's own dossier had wrongly offered
  that path and recommended block-param SSA threading. Owner ruling: **both
  condemned.** A `let mut` binding is fixed memory — `(offset, size)` in the
  frame arena (arena 0) — and `with mut` lowers by the same generic store law
  actor `state` fields use; codegen chooses nothing. The agent also widened
  three architecture caps (815→822 global, ck_lower 552→565 file / 71→72 fn)
  — disapproved; splits, not raises. Its stopped worktree
  (`agent-a869cf5e8b283f87f`) is kept read-only as reference (front-end
  plumbing possibly salvageable; lowering/codegen arm condemned). A second
  agent is dispatched under the corrected law (plan.md intrusion entry now
  states it).
- **Incident, resolved:** an orchestrator commit briefly swept the tuple
  session's *staged* files in (`e7a7d2d`); it was immediately `reset --soft`
  and re-committed as registry-only (`40be04c`). [Traits-session note: that
  staged tuple work has since landed properly as `c15d6b3` — see below.]

## What this session became

Directive: "finish the traits slice." Delivered — the traits slice is now
**functionally closed**: **T-1b** (the impl-body pipeline: impl methods join
the FnId spine; the first runtime impl dispatch in project history), **T-2**
(Prelude.ck 18 traits + 136 primitive impls with real `Floor::*` bodies live;
Types.ck traits tier live; **`PRIMITIVE_TRAITS` DELETED**, arch rule R7
red-proven), the **`not` ruling** implemented (contextual in name position —
one generic name-slot mechanism; `Not` roster landed), **T-3** (ruling 4 built:
`Ty::NamedTuple`; seal **E0745**; tuple field honesty; the generic
parameter-as-value-field read — `s.size` works), and **S7** pulled forward by
owner order (tuple values lower by the record positional-frame law;
`TupleUnsupported` deleted; first tuple fn-boundary crossing at runtime).

**The one seam catch (read this — it is the session's lesson):** S7 was
authored concurrently with T-3 in a worktree, pre-`Ty::NamedTuple`. At merge,
labeled tuple types lifted to `NamedTuple` and fell through S7's `Ty::Tuple`
arms into wildcard fallbacks (`abi_types` → one pointer word; `ty_repr` →
None) — an **accidentally-coherent wrong ABI** that still passed the stone
(consistently wrong on both call sides; the observable came from a scalar).
The orchestrator probe-proved the arm was exercised (5 eprintln hits),
reconciled both spellings through the one positional law, and only then
landed. Concurrent slices that meet at a `Ty` variant MUST be probe-verified
at merge, not assumed from green gates.

## State at stop

- Branch `wip_v2`; HEAD is this docs commit; beneath it `8c20614` (parallel
  session docs), `c15d6b3`, `40be04c`, `6c54051`, `d299c9b`, `e3e7d78`,
  `8d4d99c`, `06f56ab`. Working tree clean except untracked `docs/pitch.md`
  (owner's, deliberately uncommitted). Traits-session worktrees removed; the
  parallel session's let-mut worktree may still exist — leave it to that
  session.
- Gates at close (orchestrator-run, exact, at `c15d6b3` content): `cargo fmt
  --check` 0 · `cargo clippy --all-targets -- -D warnings` 0 · architecture
  suite **15/15** (14 prior + **R7** `r7_deleted_primitive_trait_table_stays_dead`,
  red-proven first-hand) · `stdlib_type_clean` green **non-vacuously** (full
  Prelude incl. `Not` resolves + typechecks) · untrapped ratchet **98**
  (TIGHTENED 102→98 by T-1b; `conformance.rs:69`, strict equality) ·
  `cargo test --workspace --no-fail-fast`: **149/149 cargo summaries ok —
  ZERO red.** (Counting rule, still burning sessions: count ONLY cargo's own
  summaries carrying the full "0 ignored; …; 0 filtered out" suffix; the
  embedded CkLang-harness soft-assert fixtures print 3 bare "test result:
  FAILED" lines by design.) Summary growth this session: 146 → 149
  (+`impl_dispatch_run`, +`primes_actor_garage_bitwise_run` (parallel
  session), +`tuple_fn_cross_run`).
- `dead_code = "deny"` still OFF (owner-sanctioned; closeout slice).

## Commits this session (oldest first)

| commit | what |
|---|---|
| `06f56ab` | **T-1b (impl-body pipeline)**: impl methods minted FnIds at N1 (span-keyed bridge; `(ImplId,method)→FnId` registry on the winning coherence row), resolved into `bodies_by_fn`, signatures lifted into the ordinary `SignatureTable`, driver settles span-keyed `MethodImpls`, lowering rewrites resolved MethodCall → direct data-last `Call(Ref(Item(Fn)))`. Codegen 0 LoC. Generic-impl mono deferred (gap d). KILL: the resolved-trait-method `Unsupported` dead-end. First runtime impl stone: `tests/corpus/impl_dispatch` (exit 42 in container). Ratchet 102→98. Net +377 LoC (sanctioned generic plumbing). |
| `8d4d99c` | **T-2**: live `Prelude.ck` (18 traits, 136 primitive impls, real one-line `Floor::*` bodies) + `Types.ck` traits tier (Sized/Collection/composes/Option/Error). **`PRIMITIVE_TRAITS` + `decide`'s fallback arm DELETED** (debt #4; incl. a live `interner.resolve(...)` name probe). `decide` for a scalar = plain table probe. Old `Hash` grant proven unreachable-dead. Arch **R7** (`architecture/traits.rs`), red-proven. Omitted owner-gated: `Not` (then-unruled), 2 heterogeneous delegating impls (debt #33), pending bodies (Concat/Pow/Convert/Show declarations only). Net src −19 LoC. |
| `e3e7d78` | **`not` contextual in name position** (owner ruling 2026-07-18): ONE generic mechanism (`ck_parser/src/name_slot.rs`, `expect_name` + `is_contextual_name_kw`, re-tags to Ident in the CST) wired at the 3 name-acceptance points; zero per-callsite probes. `Not` trait + `impl Not<Bool> = Floor::ieq(a,false)` live. **Debt #31 CLOSED.** 4 parser tests incl. the keyword-position negative. |
| `d299c9b` | **T-3**: `Ty::NamedTuple(Vec<(Symbol,Ty)>)` built (ruling 4 — the "labels are cosmetic" doc was wrong, rewritten); lift: ≥1 label → NamedTuple (mixed labels → empty-symbol unaddressable slot, documented, no invented diagnostic); assignability `Tuple↔NamedTuple` positional (Alloc-shaped tripwire test); tuple field honesty (Tuple name-access → E0718; NamedTuple label lookup) — **debts #23/P17 CLOSED**; seal **E0745** as a TYPE-KIND match — **debt #13 CLOSED**; `s.size` via generic `Ty::Value{name,ty}` args scan, no name probe, NO merge logic (merge question unruled AND unreachable) — **debt #11 CLOSED**. R3/R4 held by extraction. |
| `6c54051` + `40be04c` | **Parallel-session work** (see intrusion section): the bitwise drag-race corpus app + registry entry. Verified in-suite across this session's gate runs. |
| `c15d6b3` | **S7 (tuple lowering)**: tuple literal → the same transitional Record node records lower to (positional FieldInits, `Symbol(0)` names); `ty_repr` arms Tuple/NamedTuple → `plan_tuple` (positional spelling of `plan_record_fields`); ABI = FC-a wholesale (`abi_types` recurses components both spellings, `abi_layout_at` bridges structural tuples, `record_abi::field_repr` same law). **KILL: `LowerError::TupleUnsupported`** (variant+Display+helper). NamedTuple seam reconciled at merge (see lesson above). Stone: `tests/corpus/tuple_fn_cross` — named-tuple return crosses the fn boundary by word-list both ways, freestanding exit 42 (honestly scalar-sourced; component projection pending, debt #38). `slice_traits.md`'s false "lowering half is ready" claim corrected in the same commit. Alloc.ck's named-tuple return now LOWERS (dispatch has its own deps). |

Earlier sessions: floor (1), primitives (2), values V1–V4, function calls,
alloc (3) + lowering-completeness, opener + T-0 + T-1 (6) — see git history.

## NEXT SESSION — ordered work (per plan.md; traits slice done)

**0. First: check whether the parallel session's let-mut slice merged** (its
   protocol: validated worktree diff + re-disassembled bitwise `.o`). Expect
   interleaving; re-run the pickup gates on whatever HEAD you find.
**1. Turbofish slice** (`slice_turbofish.md` — re-grep anchors; debts #25/#33):
   the bare-angle `Type<Args>::method(...)` call surface + the `a::f32`
   coercion letter form. Unblocks Prelude's 2 heterogeneous delegating impls
   (still authored in root `Prelude.ck` only — land them into live Prelude in
   the same slice, closing debt #33).
**2. Operators (plan.md slice 7)** (`slice_operators.md`): parser reads
   `Operators.ck` content-first; `2 < 3` starts flowing through `Ord::lt`;
   KILL the `binop_lower` `BinOp` arms + `hir::BinOp` entirely; `&&`/`||`
   become declared operators with `if` bodies; bitwise glyphs light up (their
   traits are live since T-2; root `Operators.ck` rosters all five). The
   `+`-as-concat transitional dies here. NOTE: will likely force debt #35
   (`MethodImpls` arming beyond the fn-main path — `ckc test` bodies using
   `<`/`==` desugar to trait methods).
**3. Prelude/literals (plan.md slice 8)** (`slice_prelude.md`): world types +
   `Literal` claims + the `LiteralDSL.ck` engine; kill hardcoded String/List
   literal→type bindings; debt #14's composes diagnostic lands HERE (the
   trimmed-roster silence it depends on ends when full Types.ck lands);
   debt #32 (TypeArity concrete-tag discrimination) lands here too.
**Then**: closeout (`dead_code = "deny"` ON, `unused` tightening). Actors
   deferred; handles (10) behind actors.

## Open owner questions (none blocks the turbofish slice)

1. **Debt #12**: distinguish legal value-parameter args (`Sized<Buf,12>`) from
   a bare literal in a type slot (`impl Bar<5>`, silent today) before
   diagnosing.
2. **E0726 correct-by-design confirmation** (debt #30) — scout reads
   specialization-is-not-construction as correct; confirm before anyone
   "fixes" it.
3. (Info, no action) Mixed-label tuple `(| a: Int, Bool |)` lifts with an
   empty-symbol unaddressable slot — documented in `lift.rs`, unruled; rule
   only if it ever bites.

## Tracked-debt register (deltas from the sixth-session register; unchanged entries carry forward by number)

4. ~~`PRIMITIVE_TRAITS` name-keyed table~~ — **CLOSED by T-2 (`8d4d99c`, R7).**
11. ~~`s.size` parameter value-field~~ — **CLOSED by T-3 (`d299c9b`)**; the
    composed-`Sized` merge question stays unruled AND unreachable (no `size`
    body field exists anywhere; NO merge logic was added — resurface only if a
    trait ever declares a colliding body field).
13. ~~named-tuple seal unenforced~~ — **CLOSED by T-3 (E0745, kind-match).**
23. ~~tuple ghost-field (P17)~~ — **CLOSED by T-3** (Tuple → E0718; NamedTuple
    label lookup).
31. ~~`not` keyword collision~~ — **CLOSED (`e3e7d78`)**: contextual in name
    position, one generic mechanism, `Not` roster live.
33. heterogeneous delegating impls — unchanged; lands with the turbofish slice
    (next), which should close it.
34. impl-body fixtures diagnosing — T-1b landed it; five `tests/parser/impl/*`
    fixtures brought to full trap coverage (the 102→98 tighten). Remainder
    behaved as predicted; standing note, effectively closed.
35. **NEW — `MethodImpls` arming scope**: impl-method dispatch is settled on
    the **fn-main run path only**; the six other `lower_body_full` sites
    (actor receive, test, supervisor, cross-module, mem, state_probe) pass the
    empty table — a resolved trait-method call there stays a spanned
    `Unsupported` codegen rejects (honest, loud). Wire when actor/test bodies
    need trait calls (the operators slice will likely force it).
36. **NEW — trait-vs-impl signature conformance unchecked**: T-1b typechecks
    an impl body against the impl's OWN lifted signature (uniform, no ad-hoc
    substitution); nothing verifies that signature matches the trait's
    declaration. A mis-typed impl typechecks self-consistently today. Its own
    small pass; fold into operators or a dedicated cleanup.
37. **NEW — generic-impl mono (T-1b gap d) deferred**: instantiation args must
    come from the coherence row (`type_args_for`), NOT `generic_insts` — needs
    its own stamp channel; preserve mono's deterministic arena-order minting.
    Required for `Concat` bodies (slice 8 era).
38. **NEW — tuple component projection lowers nothing yet**: typecheck
    resolves named-tuple labels since T-3 (`Found(component_ty)`), but no
    lowering read exists; `plan_tuple` exposes `layout.fields[index].offset`
    for it (same record-projection law). Small follow-up; the `t.0` positional
    surface stays a DEAD parser path (`lower_member` Unsupported) — do not fix
    ad hoc, it is the same generic law.
All other entries (1, 5–9, 12, 14–22, 24–30, 32) carry forward unchanged.
(#1: the 2 remaining `== "Region"` probes at `state.rs:152`/`kernel.rs:177`
are module-system work; #29 un-ignores when the FS4 width-map feature lands.
The parallel session's let-mut slice tracks its own debts in plan.md
§"Owner-directed intrusion slices".)

## Operating mandates (owner-set; unchanged, plus this session's addition)

- Strict subtraction per `plan_execution.md`; orchestrator personally re-runs
  gates, grep-proves kills, applies worktree diffs to the main tree and
  re-gates there before every landing. One slice per commit on `wip_v2`.
- **Probe-first discipline held AND extended**: measure → closed brief →
  verify personally — and now **probe the seam at every concurrent-slice
  merge** (the NamedTuple/S7 ABI catch above; green gates alone did NOT catch
  it, a 5-hit eprintln probe did).
- Model ladder: orchestrator on Fable; Opus for implementation + judgment-
  dense scouting under closed briefs with stop-and-report triggers; Sonnet for
  closed mechanical slices; Haiku for sweeps. (This session: 5 Opus
  dispatches, all closed-brief, zero STOP-trigger misfires; the T-3 scout's
  runbook was decisive twice — it caught the false "lowering ready" doc claim
  and proved `s.size` needed no ruling.)
- Worktrees: create MANUALLY off `wip_v2` HEAD under `.worktrees/<name>`;
  disjoint-file slices MAY run concurrently; landings are serial,
  orchestrator-gated, **seam-probed**. Never `git checkout` to revert —
  Edit/sed-reverse; rule verbatim in briefs.
- Tuple discipline (carry VERBATIM in every brief): `Tuple<u8, usize>` unnamed ·
  `(| position: u8, size: usize |)` named tuple, sealed (E0745 now enforces),
  never in a trait · `(| 2, 3, 4 |)` the literal, always positional. Records
  are BRACE-ONLY (`Region { offset, size }`).
- Arch harness: `ck_driver/tests/architecture/` — **15 rules** (+R7, in its
  own `traits.rs`) + `stdlib_type_clean`. Untrapped ratchet at **98**
  (`conformance.rs:69`, strict equality) — ratchets ratchet. R3/R4 file/fn
  caps: held by extraction three times this session, never raised.

## Pickup checklist

```
git -C ~/Projects/CkLang log --oneline -9   # this docs HEAD; 8c20614, c15d6b3 … 06f56ab beneath
cd ~/Projects/CkLang/src/rust
cargo fmt --check && cargo clippy --all-targets -- -D warnings
cargo test --workspace --no-fail-fast       # EXPECT: 149/149 ok, ZERO red (more if let-mut merged)
```
Then read `plan.md` (incl. §"Owner-directed intrusion slices") →
`plan_execution.md` → this file → `slice_turbofish.md` (re-grep every anchor —
runbooks rot; this session proved it again: three stale-path finds and one
outright-false doc claim, all caught by scouts or probes before any wrong
edit).
