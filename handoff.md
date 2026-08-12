# Orchestrator handoff — CkLang actor system, IST → SOLL

Implementing `reports/actors/report.html` (the actors IST/SOLL review) on the
Rust v0 bootstrap. Repo `/home/baudin/Projects/CkLang`, work on branch
**`actors`** (forked from `wip_v2` @ `61f8195c`), **never `master`**. Read
`CLAUDE.md` (project + global) first, then the report.

The report is the spec. Its decision log **D1–D7** and task list **T1–T16** are
owner decisions, not suggestions. Where this file and the report disagree, this
file is later: four of the report's IST claims were already stale when the work
started, and each correction is recorded below with its evidence.

## State at handoff

`actors` = `e353a28b`, **20 commits ahead of `wip_v2`**, nothing merged to
`wip_v2`, nothing pushed, no worktrees left open.

```
unset RUSTUP_TOOLCHAIN && ./scripts/test.sh     # exit 0
  cargo fmt --check                             clean
  cargo clippy --workspace --all-targets -- -D warnings    0 warnings
  cargo test --workspace                        1392 passed · 0 failed · 1 ignored
```

`tests/capability/` = **35 cells** (`CELL_COUNT` 35, asserted from both sides).
`tests/corpus_test_run/` = 118 apps. `tests/corpus_parked/` = 4
(`dummy_supervisor`, `route`, `scheduler_tick`, `todo`).

| phase | tasks | state |
|---|---|---|
| 0 — stop the bleeding | T1, T2, T3 | **done** (T3 was already fixed) |
| 1 — an honest surface | T4, T5, T6, T7 | **done** |
| 2 — the mailbox (D1/D2/D3/D5) | T8, T9, T10, T11 | **done** |
| 3 — the drive (D4/D7) | T12, T13, T14 | **in progress** on `actors-tick2` |
| 4 — latency + gates | T15, T16 | waits on T13 |

## PRIORITY 1 — the drive: IN PROGRESS on `actors-tick2`

**There is no blocker.** An earlier attempt (branch `actors-tick`, now merged as
a docs-only commit) stopped, claiming D4 was impossible without `Function<Ret>`
and escalated it as an owner decision. **The owner rejected that conclusion and
it is disproven.** The reasoning below is what the drive is being built on;
`docs/decisions/decisions-scheduler-model.md`'s supersede bullet has since been
corrected (branch `actors-docs`, 2026-08-12) to withdraw the stop's text — what
remains is building the drive itself: the `tick` codegen arm, whole-program
registration numbering, and the `build_pump` fix for actors spawned inside a
`receive`.

### Why the stop was wrong

It assumed `intrinsic.tick` can only lower to an **inlined loop at the
registration site**, so a second registration nests inside the first and never
returns. That contradicts the floor's own text. `Floor.ck:154-156`:

> **NOT a loop the program runs. It REGISTERS `handler` to fire every
> `interval`, indefinitely. Returns a `TickHandle` for `defer` teardown.**

`plan_intrinsics.md:110` says the same. `setInterval` **returns immediately** —
so `ck_start` registers and returns, `spawn` completes, and the next actor
registers its own. Nothing nests.

The second half collapsed with it. The stop said routing a timer entry to an
actor needs a program-wide `match kind -> Mod::ck_drain(cell, id)` that nothing
can generate, because `desugar_actors` runs per file during module discovery.
**The desugar does not need to generate it — codegen does, and codegen sees the
whole program.** It links one object; every `intrinsic.tick` call site is visible
there.

The citations in that stop are real (`Types.ck:68`, `plan_intrinsics.md` §2a) and
they do constrain the handler to have no runtime representation. **They do not
force a loop at the call site.** Verifying a report's citations is not verifying
its conclusion — see the lessons section.

### The lowering being built

- **Registration** appends `(interval, site_index, captured values)` to a
  program-wide timer table. Data, not code. Returns a `TickHandle`; control
  continues.
- **The one recurrence** lives in the program's entry shell, emitted by the
  compiler. This is the sanctioned non-1:1 grain — exactly one loop, owned by
  `tick`.
- **Each registration site's handler body is inlined into its own arm**, selected
  by the table entry's index. Code in the arms, data in the table — "the closure
  destructured into data", the shape `Clock::register(clock, interval, mailbox,
  msg)` already ships.

**Each site already knows its module statically.** The registration inside
`Mod`'s generated `ck_start` has `Mod::ck_drain` in scope as an ordinary
monomorphic call and `cell`/`id` as ordinary values, so that site's arm is just
`Mod::ck_drain(cell, id)`. **The compiler numbers registration SITES — which it
can see — not actor KINDS, which the per-file desugar cannot.** No
`Function<Ret>`, no stored function pointers, no kind tag in the `Supervisor`
registry, no new synthesis phase in `ck_load`.

**The precedent already runs in this tree:** `ck_codegen/src/test_object.rs`
builds exactly this shape — a driver-synthesized entry body carrying one
`Test::run_one(actor_id, name, FuncAddr(behavior))` per discovered `test fn`,
artifacts shared across the one object. A whole-program table of per-site entries
emitted at codegen is established machinery here, not a new idea.

### Still to do in this phase

T12 register the leaf (`Floor.ck:160`, currently commented out) — the ISA grows
by this and nothing else. T13 per-actor registration in the generated `ck_start`
with `defer` teardown, the reentrancy guard, then **delete `build_pump` and
`collect_spawn_targets`**. T14 quantum K = the `concurrency N` already written on
the slot (no new surface; the tick bound becomes `Σ over receive fns of
N × worst handler`, from the same numbers the size law folds).

**Ordering hazard:** `67760b30` made `ck_start` mint and register *before* the
user's `spawn` body, so an actor is addressable before it is initialised. **The
tick must not fire before `spawn` completes.**

When it lands: **`E0313` is deleted** (it refused exactly the pump-shaped
use-after-free and loses its trigger) and `root_pump_self_stop.cktest` moves from
`typecheck: E0313` to `runs: 0`; `despawn` gets its real implementation from the
tick's `defer` if it falls out, moving `E0314`'s cell forward.

**Until it lands, `build_pump` stays** — deleting it first leaves no drive at all.

## What landed, by phase

### Phase 0

| commit | what |
|---|---|
| `28bcf07b` + `3c4cbd92` | **T2** — scheduler decision doc status: locked, implemented at `5654a8dc`, **removed** at `4f918d37`, no implementation today, superseded by D4. Model section byte-unchanged |
| `67760b30` | **T1** — both SIGSEGVs |

**T1, h2 (`stop()` inside `spawn`) — fixed, permanently.** `ck_start` ran
`ActorSpawn::spawn(c)` and only *then* registered and wrote `c.id` — into a
region the user's `spawn` had already `munmap`ed. Minting now precedes the user
body. The old order was independently wrong: the `stop` it invited deregistered
id `0` (never minted) and leaked the row `ck_start` was about to create.

**T1, h3 (receive-less root that starts children and self-stops) — refused,
`E0313`.** The unsafe code is compiler-generated: a receive-less actor has one
entry, so any `stop` it reaches runs strictly before the appended pump —
use-after-free *by construction*. Reachability is transitive over the helper call
graph, reusing the existing `TouchCx` fixpoint (factored to `close_over_calls`).

> **E0313 is temporary and must die with the pump.** When T13 lands,
> `tests/capability/root_pump_self_stop.cktest` moves from `typecheck: E0313` to
> `runs: 0`. The matrix gate will refuse to pass until that line is rewritten —
> that is the mechanism working, not an obstacle.

**T3 needed nothing.** `raise_trap` was already green, fixed by `03c803ae`
(`emit_defer_expr` lowered the defer body in *value* position, so a tail-less
`defer { … }` routed to `lower_block_value`, which honestly allocated
`Unsupported`). The report's "1 failing gate" headline is stale.

### Phase 1

| commit | what |
|---|---|
| `28686428` | **T6** — `ckc sizes` counts the mailbox; calculated ≥ measured is a **gate** |
| `a3457923` | **T5** — a receive-less actor has no mailbox, and its drain says so |
| `a6efc728` | **T4** — `despawn` refused (`E0314`) rather than expanded into a helper nobody calls |
| `63dd78a9` | a helper that reaches nothing is a `fn`, not an unselectable trait row |
| `f2db41f5` + `73f9d7c2` | the pinned-compiler gate gets its missing unit tier |
| `0115ba4f`…`d4383c4c` | **T7** — diagnostics cite written source; self-sends resolve; the loader stops swallowing parse errors |

**T5** emits `ck_drain` unconditionally rather than teaching the pump to skip
receive-less targets: `build_pump` is *page-local*, so "does that target declare
receives?" is a fact only the target's own expansion holds — asking it from the
pump would be a cross-page name probe. A receive-less actor's drain is
`fn ck_drain(cell, id) -> Int { 0 }` with no ring text at all. `spawn_pending`
un-parked as `tests/corpus_test_run/spawn_births` (renamed on the
`send_pending` → `send_lowers` precedent).

**The report's "effectful helper / one Floor IR gap" row was wrong.** It is not a
Floor IR gap, has nothing to do with effects, and is not shared with
`raise_trap`. `emit_helper_trait` joined the receiver only when `takes_c(name)`,
so a helper touching no actor-scope binding landed in the per-actor trait with
**no `T` in its signature** — unselectable by coherence. Fixed by hoisting such
helpers to free `fn`s, *not* by forcing `c: T` on every helper: `takes_c` is the
purity-tier test T15 must read, and overriding it is what T15 says to stop doing.

**T7 is more than cosmetics.** `LoadedFile` only ever stored *desugared* text for
rendering, so even `E0312` — recorded in the matrix as fixed — was still
caretting into generated source; it had been de-cascaded, never fixed. Now
`LoadedFile.written_src` + `ck_load::is_desugar_native` (a closed set of the
desugar's own codes) picks written source for those. Self-sends resolve
(`record_head_module_fallback` reached value position but not
`resolve_constructor_path`; and `self` was **not in the desugar's rewrite table
at all**). `E0736`/`E0737` replace generated-symbol leakage. And `loader::ingest`
unconditionally reassigned `parsed` to the second parse — **parse errors inside
an actor block were discarded entirely**; the desugar now only runs when the
written text parses clean.

### Phase 2 — the mailbox (this is the heart of the SOLL)

| commit | what |
|---|---|
| `1e03ad58` | **T8** — `concurrency N` tail clause, default 4, capped 1024 |
| `d5ed6610` | **T9+T11** — one mailbox per receive fn, ordered by arrival stamp |
| `6750a0c0` | **T10** — a slot is free / filled / **running**, and running is guarded |

- **One mailbox per receive fn**, each typed to one message, sized
  `stamp + sizeof(M)` — no padding to the fattest type. Consecutive behind the
  record in the same region: one `mmap`, one `munmap`. `records_04` shows the
  split working: `Requester` 400 B, `Mutator` 656 B, where the shared ring sized
  both at the fatter.
- **`tests/corpus/stdlib/Slots.ck`** — a new pure-CkLang unit, deliberately *not*
  a second mode on `Ring.ck`. Ring is a cursor structure whose every verb is
  defined by read/write cursors; a slot array redefines all of them. The argument
  is written at the top of `Slots.ck`.
- **The slot word IS the arrival stamp and its sign IS the state**: `0` free,
  `s>0` filled at stamp `s`, `s<0` running. Three states, no extra memory, and it
  replaces the dispatch tag the shared ring needed.
- **The stamp is derived, not stored** — `1 + highest resident stamp across this
  actor's mailboxes`, so the size law stays literally
  `16 + sizeof(state) + Σ(header + N × (stamp + sizeof M))` with nothing hidden.
  Cost: an O(Σ N) scan per enqueue, bounded `while<1024>` — which is also why
  `concurrency` caps at 1024 (the cap and the scan bound are one number).
- **`counter` / `counter_inc` now declare `concurrency 5`.** Their spawn bodies
  send five before any drain; the default is 4. The bound was always there,
  invisible at 8 — it is now the author's, and overrunning it names the slot and
  its declared number.
- **T10 scoped honestly:** `running` spans the handler call and is guarded
  (`ck_done` probes the registry via `peek_base` before touching the slot,
  because a handler may lawfully `stop()` its own actor). But with a synchronous
  run-to-completion drain, running and free still differ only for the duration of
  one call. It becomes load-bearing at T15 and at whatever slice introduces
  `await`.
- **`concurrency N` = queue depth**, recorded in `docs/actors.md` and
  `Slots.ckh`. `CLAUDE.md` defines a block as "the message plus the max transient
  of the chain"; the two numbers coincide today (a handler runs on the drain's
  own stack) and diverge the moment `await` lands. The next slice inherits the
  question **stated**.

## Corrections to the report — do not re-derive these

1. **T3 was already fixed** (`03c803ae`). The "1 failing gate / 2 SIGSEGVs"
   headline overstates by one.
2. **The 808 B worked example names the wrong actor.** It belongs to
   `records_04`'s **`Requester`** (`Reply { p: Person }`, 88 B). `Mutator`'s
   `Update` carries a `Person` *plus* an `Address` *plus* a reply handle = 152 B,
   so its honest ring was 1320 B. The report counted only the embedded `Person`.
3. **The "effectful helper" row is misdiagnosed** — see Phase 1 above.
4. **The `Clock::register` fork does not skip T12** — see PRIORITY 1.
5. **`E0312` was never actually fixed**, only de-cascaded (found by T7).

## The four "mysterious" SIGSEGVs — solved, and the gate that was missing

Four different test binaries (`sizes_query`, `reproducible_emit`,
`serve_equivalence`, `capability`) each died once with signal 11 during
full-workspace runs and passed on re-run. **All four are the known rustc 1.96.0
`Vec::into_iter` drop-glue miscompile** that `src/rust/rust-toolchain.toml` pins
1.97.1 against.

**This shell exports `RUSTUP_TOOLCHAIN=1.96.0`, which silently overrides the
pin.** The guard (`scripts/lib/toolchain-guard.sh`) is sourced by `scripts/test.sh`
and `.githooks/pre-commit` — layers 2 and 3 — but **nothing guarded a bare
`cargo test -p <crate>`**, which is every agent's inner-loop command.

Closed: `ck_driver/build.rs` captures the compiling rustc + the pinned channel;
`ck_driver/tests/toolchain_pin.rs` compares them with the shell guard's exact
version-component-boundary semantics. Verified both directions (passes 1.97.1,
fails 1.96.0 with the full diagnostic).

> **Always `unset RUSTUP_TOOLCHAIN` before any cargo command.** A green run on
> the wrong compiler proves nothing.

## Method that worked — keep it

- **One worktree per task, off `actors`**, merged back with `--no-ff`, branch and
  worktree deleted on merge. `git worktree add .worktrees/actors-<task> -b
  actors-<task> actors`.
- **Two concurrent building agents, maximum.** `src/rust/.cargo/config.toml` pins
  `jobs = 12`; two builds is 24 of 32 cores with the owner's session on the rest.
  The cap is not ours to raise.
- **Every brief said: reproduce the IST before implementing.** That is what
  caught corrections 1–4 above. Two tasks correctly returned near-zero diffs.
- **Every brief carried a hard stop-condition** for design-level blockers. Phase 3
  used it, which is why the tree is green rather than half-driven.
- **Review every diff before merging.** Two attempts weakened a gate to fit new
  work rather than fitting the work to the gate (below).

## Hard-won lessons — read before touching anything

1. **A gate weakened to admit new code is the failure mode that hides in a good
   diff.** Caught twice: `MAX_FILE_LOC` raised 862 → 887 so a new test would fit
   `lib.rs` (reverted — the test moved to its own target; build-script
   `cargo::rustc-env` reaches every target of a package, so the stated reason was
   also false). Watch for a lone constant changing in an otherwise clean diff.
2. **Sub-agents are right often enough to argue with.** The Phase-2 agent
   rejected my instructed commit split with a correct argument — the stamp *is*
   the occupancy, so T9+T11-then-T10 would have required a `Ring::newest`
   accessor whose only purpose was to be deleted one commit later, the
   "delete and re-register elsewhere" move the floor-drift lock exists to kill.
3. **And wrong often enough to verify — including their conclusions, not just
   their citations.** The Phase-3 stop cited `Types.ck:68` and
   `plan_intrinsics.md` §2a accurately, and I checked both against the source
   before accepting it. **The citations were real and the conclusion did not
   follow from them** — and `Floor.ck` said the opposite two lines above the line
   that was quoted. Verifying that a report's sources say what it claims is not
   verifying that they support what it concludes. The owner caught this; I did
   not. When an agent reports a design-level impossibility, re-derive the
   inference, not just the quotes.
4. **The report's IST is a snapshot, not a standing truth.** It was pinned at
   `165fcc1d`; `actors` forked 8 commits later.

## Open follow-ups (none blocking)

- **A redundant `E0301` rides alongside `E0736`** — the generated
  `ck_send_Unhandled(...)` call is committed before the cross-file check runs.
  Documented in the cell and in code, not silently dropped.
- **The generated trait *declaration* drops a helper's `effect` clause while the
  impl keeps it.** Probed, real, benign today (`counter` ships the mismatch and
  runs). Not a one-word fix: a helper with no written return type has empty tail
  text where the declaration needs `-> Unit`.
- **`Actor::start::<…>()` in statement position** (no `let`) is still
  `unsupported Floor IR form`. Re-probed at `f604d978`. Nothing pins it.
- **`ckc sizes`' call-stack region is still hardcoded 0** (pre-existing, FS5.1
  seam). Now that `--mem` is a real gate, a program whose true stack exceeds the
  calculated 0 could fail it. Intended consequence; worth the owner's awareness.
- **`Mailbox::from_terms` treats a file's width seats together** — correct for
  today's one-actor-per-file corpus, unbuilt for a multi-actor page.
- **T16 (revive the parked gates)** — `scheduler_tick` must be *rewritten*
  against the per-actor tick, not revived as written; `dummy_supervisor`'s thesis
  was superseded by §2a/§5 and may be right to retire. Both wait on T13.

## Owner decisions honoured this run — do not relitigate

- The floor did **not** grow. No new intrinsic, no codegen arm keyed on a stdlib
  name, no driver-synthesized body. `Slots.ck` is CkLang.
- The cycle leaf stays dead (D7).
- `despawn`'s real implementation rides T13; `E0314` is the interim refusal.
- Supervision stays out of scope — it needs `trap`, which now lowers, so the
  ground is prepared but nothing was built on it.

## Gates to run before landing anything

```
unset RUSTUP_TOOLCHAIN
./scripts/test.sh          # fmt + clippy -D warnings + cargo test --workspace
```
Baseline to beat: **1392 passed · 0 failed · 1 ignored, 0 clippy warnings.**
`CELL_COUNT` = 35, asserted from both sides — adding *or* deleting a cell fails
until the number moves in the same commit. **No LoC cap raised** — split the
module instead. Report exact counts.

**Proof standard:** the report's own — a claim about what the compiler does is
worth nothing without the probe that produced it. Do not write "X does not work"
into any artifact without having run the smallest program that shows it.
