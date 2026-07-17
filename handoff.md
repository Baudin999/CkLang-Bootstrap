# Handoff — CkLang root re-architecture (`wip_v2`)

Owner-requested transition document (2026-07-17, end of fifth session). Every
claim below was **machine-verified in the writing session** — gates run by the
orchestrator (never inherited from a sub-agent's self-report), kills
grep-proven, arch red-proofs by Edit-reversal, probe exit codes re-run
first-hand. `plan.md` is the sole order authority; this file is a witness,
never a blueprint. It is the ONLY sanctioned memory file (owner decision; no
MEMORY.md, no other state files — ever).

## What this session became

Planned as "the alloc slice"; became **the lowering-completeness session**.
Pre-dispatch probing found that the values/FC slices, green by their own DoDs,
had left the compiler non-total: `Region` never resolved cross-module, so an
entire layer ran on unchecked coincidences — ~250 unchecked width literals, an
`os_acquire` whose documented (offset,size) pairing was never implemented, an
arena addressing off a one-word accident, syscalls handed frame pointers, a
`store::<Region>` silently persisting a dangling stack address. Each slice
below makes the compiler actually look; each gate makes it impossible to stop
looking. **The alloc slice (plan.md slice 3) is COMPLETE**; the substrate for
traits is verified ready.

## State at stop

- Branch `wip_v2`; HEAD is this handoff/docs commit, `cbde9f9` beneath it.
  Working tree clean.
- Gates at close (orchestrator-run): `cargo fmt --check` 0 ·
  `cargo clippy --all-targets -- -D warnings` 0 · architecture suite **14/14**
  (red-proofs by Edit-reversal) · untrapped ratchet **TIGHTENED 112→102** ·
  `cargo test --workspace --no-fail-fast`: **exactly 4 failing binaries of
  126** (`actor_state_run`, `clock_tick_run`, `clock_coalesce_run`,
  `scheduler_tick_run` — precisely rooted, §"next session opener" below;
  everything else green, including the whole formerly-red Meta/actor/test/
  primes/mailbox family). NOTE: plain `cargo test --workspace` FAIL-FASTS at
  the first red binary — always enumerate with `--no-fail-fast`.
- Stones re-run first-hand at close: `alloc_roundtrip` 42 · `arena_oom` 101
  (its correct OOM raise) · `freestanding_mem` 42 (now an HONEST cross-mmap
  test) · `generic_thread` 42 · `generic_cross_module` 42 · `record_totality`
  42 · `record_cross_module` 42.
- `dead_code = "deny"` still OFF (owner-sanctioned; closeout slice).

## Commits this session (oldest first)

| commit | what |
|---|---|
| `1ef9b93` | **docs**: `Region(a,b)` positional construction was a SPELLING ERROR (owner) — records are brace-only; Alloc.ck corrected (+ `Floor::` spelling, `::<T>` pins). |
| `5ed0785` | **docs(values §1b)**: owner rulings — value-receiver rule (`<value>::<type>` coercion vs `<type\|module>::<member>` access, resolved AT RESOLUTION; no case convention); alias-carries-its-bound (`"hi"::String` legal, `[]::List<Int,2>` spells args); populated re-bound = one-way fit-gated coercion. Debt #21 fully ruled. |
| `53cc7c6` | **L1 — the record lowering law becomes TOTAL**: layout-law recorded-type fallback; recursive record materializer (`ck_codegen/src/record_value.rs`); cross-module fns get REAL ABI tables (were EMPTY `::default()` — the big one); `= expr` record-return seeding fell out; `list_locals`. Debt #18 CLOSED (nested records cross inline). Stones: `record_totality`, `record_cross_module`. |
| `4a16881`/`beec1ca` | **L3 — generics + the check gate**: `Instantiation::apply` erased symbolic Var pins (E0722 false positive on `fn wrap<T> = identity::<T>(v)`) → uniform verbatim substitution. `ckc check <dir>` now runs the run path's type cascade (it ran NO type checker — type errors reported CLEAN); shared `run_type_cascade` so check/run cannot diverge; `--traps` stays resolution-only. Stone `generic_thread` (red-proven). |
| `314e64f` | **docs(alloc)**: `Alloc.ckh` authored (E0302 — module fns private without a header); measured facts into `slice_alloc.md`. |
| `27a06d6` | **docs(traits/values) — FIVE owner rulings**: (1) E0730 scoped to method-sugar traits, operator traits `Add<A,B,R>` exempt (`fn add(a:A,b:B)` lawful); (2) `= expr` bodies legal in impl/trait (unify fn-body parsing); (3) `Floor::` canonical (design .ck files respelled); (4) NamedTuple = its own internal type carrying (label,type) pairs, seal = type-kind check, generated `value1..N` labels sanctioned; (5) bare-width literals conform — the 2026-05-28 lock STANDS. |
| `369f7be` | **wip(alloc) CHECKPOINT** (documented red middle, plan_execution §1): Memory.ck/.ckh DELETED; `("Memory")` intrinsics row + both SyscallSpec arms + both CONDEMNED_COMPOUNDS rows DELETED; 80 corpus rewires `Memory::`→`Alloc::` (os_release 1-arg); Alloc.ck+ckh live; **nominal roster** (cross-unit type-position + constructor-head resolution — before it, `fn f(r: Bogus)` silently lifted `Unknown`); width table total (`u64`/`usize` are word ints — the owner's "align the types"); Arena.ck type-clean `usize` end-to-end. |
| `3420ff1` | **docs(handles)**: `plan_handles.md` leaf (Handle<R> projection + `Alloc::read/write<R>` — Alloc-never-Floor; `size_of` stays dead; wire-format question reserved) hooked as plan.md slice 10, DEFERRED behind actors. |
| `37a45f1` | **feat(alloc) — slice 3 COMPLETE** (with `369f7be`): **IntrinsicReshape** (intrinsic-body operand expressions materialize through ordinary evaluation incl. record projection — `handle_at`'s `base.offset` was silently dropped, emitting `iadd(&frame,at)`; asm-proven fixed; threaded through ALL emission paths); **honest `of_str`** (the condemned compound emits a real 2-word Region); **the DOCUMENTED syscall rebase** (Region-typed arg passes `.offset` — byte-level proven on write_bytes; clock_gettime uncorrupted); `for_loop` dup-symbol dedup by FnId; `emit_arg` BinaryOp arm (mailbox green); record-layouts threaded into supervisor/receive/state_probe/mem paths; `emit_alloc` passes the flattened arena cell; 231 width pins; `openat(path: String)` (owner-sanctioned); 2 goldens re-blessed with TRUE E0719/E0731 and brought under `#trap` (ratchet 112→102); stone `alloc_roundtrip` + gate; **`stdlib_type_clean.rs`** error-level gate (the stdlib closure carries ZERO type diagnostics, forever); arch red-proven. |
| `cbde9f9` | **merge `l6-stamps` (`60a83d9`) — cross-module generic monomorphization**: measured REAL (4/4 probes refused "outside LC6's frame"); GenericStamps threaded through the cross-module path (the third table, after L1's two); per-body stamps so generics THREAD cross-module; stone `generic_cross_module`. **Unblocks Prelude.ck's impls called from apps — the traits session's substrate.** |

Earlier sessions: slices 1 (floor) + 2 (primitives); values V1–V4; function
calls FC-a/FC-b — see the git history of this file.

## Decisions of note this session (owner unless marked)

- All FIVE traits-blocking rulings + all FOUR §1b rulings (see `27a06d6`,
  `5ed0785`) — **no open design decisions remain for traits or §1b.**
- **Option A on the unmasked literals**: the code conforms to the locked
  bare-literal rule; pins landed; the stdlib-type-clean gate holds it.
- **The producer fix IS the alloc slice** (orchestrator): growing the condemned
  `os_acquire` arm to emit 2 words was refused; deleting it and letting
  Alloc.ck's record construction BE the pairing is the project's thesis.
- **Fix-forward over land-red** (owner): the 34 mid-slice reds were driven to 4.
- `openat(path: String)` Floor.ckh signature sanctioned (aligns the declaration
  with what `Marshal::OpenAt` already does; debt #6 keeps the re-expression).
- **Layer A/B "typed handles" proposal**: ruled good-but-deferred →
  `plan_handles.md` (slice 10, behind actors). Not needed for traits.
- **L2 (tuple lowering) deferred to the traits session**: measured — the
  checker fail-softs ANY field on a tuple silently (`field_access.rs:112`);
  labels exist nowhere at lowering time; ruling (4) provides the NamedTuple
  answer; the lowering half is ready to drop in once labels land.
- Orchestrator process: auto-worktrees gave one agent a 152-commit-stale base —
  create worktrees MANUALLY off `wip_v2` HEAD (`.worktrees/<name>`,
  hook-enforced). One sub-agent used `git checkout` to revert (own files only,
  verified lossless) — the rule now rides VERBATIM in every brief.

## NEXT SESSION — ordered work

**1. Session opener — green the last 4 binaries (small, fully rooted):**
   - `clock_tick`/`clock_coalesce`/`scheduler_tick`: `Clock.ck`/`Scheduler.ck`
     spell `Floor::store::<Region>`/`load::<Region>` — a 2-word value through a
     1-word 1:1 leaf; codegen silently persists the frame pointer (dangling).
     Fix = (a) stdlib conformance: persist the 1-word `offset`
     (`store::<usize>`) and reconstruct the Region with its statically-known
     size; (b) the leaf REFUSES a multi-word `T` with a real diagnostic (width
     check in the existing generic path — no name arm). Multi-word persistence
     is `Alloc::write<R>`'s future job (`plan_handles.md`).
   - `actor_state`: distinct lowering gap in the actor-state probe path
     (`receive<Int>` + `with mut` → "unsupported Floor IR") — root, then fix or
     precisely re-file.
**2. The §1b two-surface slice** → runbook **`slice_turbofish.md`** (authored
   this session; all rulings settled; ~326 coercion sites + the 231 pins
   migrate to letter form; ALSO owns the `i64→usize` conversion-turbofish
   MISCOMPILE — fix or honest error).
**3. TRAITS** → `slice_traits.md` **including its 2026-07-17 APPENDIX** (the
   scout's measured state; supersedes the older runbook text where they
   disagree). Sub-slices T-0 (parser: `= expr` + E0046) → T-1 (coherence key →
   `(TraitId, TypeArity[≤6])` + E0730 scoping) → T-2 (land Prelude.ck + full
   Types.ck; DELETE `PRIMITIVE_TRAITS`) → T-3 (fail-soft cleanups + `s.size`;
   gated on the NamedTuple/tuple slice). All rulings in place; Prelude bodies
   measured at 240 errors until T-0/T-1 land.
Then: operators (7), prelude/literals (8), closeout (9). Actors deferred;
handles (10) deferred behind actors.

## Tracked-debt register (each entry has an owner; none may rot)

1. Three `== "Region"` string probes (`ck_driver` fn_main.rs/state.rs/
   kernel.rs) — module-system work; re-measure post-alloc.
2. ~~Memory.ck rump~~ — **CLOSED by the alloc slice (`37a45f1`).**
3. ~~Ty::String/EmptyString~~ — closed (prior session).
4. `PRIMITIVE_TRAITS` fallback (`coherence.rs:55,159-173`) — traits T-2.
5. Literal-tie spellings in `ck_hir/src/leaf.rs` — literals slice.
6. String/Region/Handle unification (`of_str` is now an HONEST 2-word Region;
   `openat` takes String; the String-convenience tier re-expression remains) —
   prelude/String.
7. `dead_code = "deny"` off — closeout.
8. Alias-transparency diagnostics — module-system.
9. `fn tick` commented — actors.
10. E0046 impl-member surface — traits T-0.
11. `s.size` parameter value-field — traits T-3 (confirm one-field question,
    slice_traits appendix).
12. Literal in a TYPE slot silent (`ast.rs:323`) — traits T-3.
13. Named-tuple seal unenforced — traits T-3 (via NamedTuple, ruling 4).
14. Unknown-composed-trait silent — traits T-2/T-3 (sequencing: must stay
    silent until the full Types.ck lands).
15. ~~Ty::Tuple label erasure~~ — **RULED** (NamedTuple type); implementation =
    the tuple slice (with T-3).
16. Rep-component generics lift to Unknown — record-field-generics slice.
17. E0741 span oddity — values-area/literals.
18. ~~Nested-record crossing~~ — **CLOSED by L1 (`53cc7c6`).**
19. Transitional `+`-as-concat (`binop_lower.rs:51-53`) — operators.
20. `Panic::raise` hint width relaxation — traits.
21. ~~§1b two-turbofish split~~ — **RULED (all four questions)**; implementation
    = `slice_turbofish.md` (next session item 2).
22. Stale doc-comments re deleted constructs — Haiku sweep riding any slice
    (now also: prose `Floor.` dot-spellings in plan.md/older docs).
23. **NEW — tuple field access fail-softs silently** (`field_access.rs:112`
    Opaque → Unknown, `t.nonexistent` checks clean) — tuple slice/T-3.
24. **NEW, SOUNDNESS — a module carrying a FILTERED type error MISCOMPILES**
    call-result record projections (gdb-proven `&frame` corruption; root cause
    E deep form). Mitigated: the stdlib-type-clean gate holds filtered stdlib
    errors at zero; app errors abort compilation. Owner: a lowering follow-up
    (refuse, never miscompile, under any filtered error).
25. **NEW, SOUNDNESS — `i64→usize` conversion turbofish miscompiles** (checks
    clean, segfaults) — `slice_turbofish.md` owns (fix or honest error).
26. **NEW — `store::<T>`/`load::<T>` accept multi-word T and silently persist
    a frame pointer** — next-session opener (the 3 clock/scheduler reds).
27. **NEW — actor_state probe lowering gap** — next-session opener (the 4th
    red).
28. **NEW — `Alloc::alloc` declared+latent** (named-tuple return) — tuple
    slice; `arena_over`/`reset` also latent (3-word `Arena` return exceeds the
    2-register integer-return ABI; StructReturn unimplemented) — function-calls
    follow-up.
29. **NEW — `Alloc::read/write<T>` declared, cross-module generics now LANDED
    (`cbde9f9`) but no stone exercises them** — add coverage (likely trivial
    now; first probe of the traits session).
30. **NEW — E0726/E0718 in `tests/types` unruled** (scout: E0726 reads
    correct-by-design — specialization ≠ construction) — traits session,
    owner confirms before anyone "fixes" it.

## Operating mandates (owner-set; unchanged unless noted)

- Strict subtraction per `plan_execution.md`; orchestrator personally re-runs
  gates, grep-proves kills, red-proves arch-tests. One slice per commit on
  `wip_v2` (a documented red-middle checkpoint is sanctioned mid-slice).
- **Probe-first discipline (proved out this session, now the rule):** measure →
  closed brief → verify against the probe checklist personally. It caught the
  spelling error, the E0302 header, 5 lowering root causes, the 240-error
  traits reality, and every masked coincidence. Sub-agent self-reports are
  verified against orchestrator-run probes EVERY slice.
- Model ladder: Opus for implementation + judgment-dense scouting under closed
  briefs with stop-and-report triggers (they fired correctly ~6× this session,
  every stop legitimate); Haiku for inventory sweeps; orchestrator on Fable.
- Worktrees: create MANUALLY off `wip_v2` HEAD under `.worktrees/<name>`.
  Never `git checkout` to revert — Edit/sed-reverse; rule verbatim in briefs.
- Tuple discipline (carry VERBATIM in every brief): `Tuple<u8, usize>` unnamed ·
  `(| position: u8, size: usize |)` named tuple, sealed, never in a trait ·
  `(| 2, 3, 4 |)` the literal.
- Arch harness: `ck_driver/tests/architecture/` — R1–R6, P1–P3, V1–V3, F-rules
  + `stdlib_type_clean.rs` (error-level). Ratchet at **102** — ratchets ratchet.

## Pickup checklist

```
git -C ~/Projects/CkLang log --oneline -4   # this handoff commit; cbde9f9, 37a45f1 beneath
cd ~/Projects/CkLang/src/rust
cargo fmt --check && cargo clippy --all-targets -- -D warnings
cargo test --workspace --no-fail-fast       # EXPECT exactly 4 failing binaries:
                                            # actor_state_run, clock_tick_run,
                                            # clock_coalesce_run, scheduler_tick_run
```
Then read `plan.md` → `plan_execution.md` → this file → the opener item (the 4
reds), then `slice_turbofish.md`, then `slice_traits.md` WITH its appendix.
Re-grep every anchor — runbooks rot; this session proved it four times.
