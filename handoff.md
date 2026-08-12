# Orchestrator handoff — CkLang actors

## Start here

**The work is on branch `actors`, not on `wip_v2` and never on `master`.**
`wip_v2` carries this file only, as a pointer; every commit described below
lives on `actors`.

```sh
cd /home/baudin/Projects/CkLang
git checkout actors                  # 3c09b9ed or later
git worktree add .worktrees/actors-<task> -b actors-<task> actors
```

Work in that worktree, merge back to `actors` with `--no-ff`, then delete the
branch and the worktree. Read `CLAUDE.md` (project + global) first; this file
assumes it.

The spec is `reports/actors/report.html` — its decision log **D1–D7** and task
list **T1–T16** are owner decisions. **T1–T14 and T16 are done.** T15 remains.

## State

```
unset RUSTUP_TOOLCHAIN && ./scripts/test.sh     # exit 0
  cargo fmt --check                             clean
  cargo clippy --workspace --all-targets -- -D warnings    0 warnings
  cargo test --workspace                        1413 passed · 0 failed · 1 ignored
```

`tests/capability/` = **141 cells** (`CELL_COUNT` 141, asserted both directions).
`tests/corpus_test_run/` = 124 apps. `tests/corpus_parked/` = 2 (`route`,
`todo`), each with a reproduced reason in that directory's `README.md`.

**Before any cargo command:** `unset RUSTUP_TOOLCHAIN`, and check that
`cd src/rust && rustc --version` prints `1.97.1` with **no `(Arch Linux …)`
suffix**. If it does, `export PATH="$HOME/.cargo/bin:$PATH"`. The guard now
enforces this, so a wrong toolchain fails loudly instead of silently.

## The actor API, as it now stands

**An actor is a runtime boundary. Nothing else.** State is a value passed to the
functions; there is no ambient cell.

**The floor grew by exactly one leaf and will not grow again.**

```ck
fn tick(handler: Fn(Region, Int) -> Int, cell: Region, id: Int, interval: i64) -> TickHandle
```

- It **registers and returns immediately**. It is not a loop. A second
  registration does not nest inside the first.
- The handler is **inlined at its registration site** — the compiler numbers
  registration SITES and emits a static tag → **direct call**. Never a stored
  function pointer. `SANCTIONED_OPCODES` holds exactly `tick`; a second opcode
  is an owner decision, not yours.
- Captures ride as **ordinary arguments** (`cell`, `id`). There is no closure.
- Exactly **one** recurrence exists, in the entry shell, emitted only when the
  program has tick sites. **Program exit is the last active row going away.**

**`Fn(T, U) -> R` is real type syntax** (owner, 2026-08-12). It may be *named*
at a boundary and never stored: a record field of fn type is refused at
lowering, a call *through* a fn-typed value is refused at codegen. Both pinned
as cells.

**Teardown.** `Tick::stop(h)` writes 0 through the handle; `Tick::arm(h)` writes
1. The handle **is** the row's active-word address — which is why no second
opcode was needed.

- A **function** owning a registration for its own body releases it with
  `defer Tick::stop(h)`.
- An **actor's** registration outlives the call that made it, so an actor keeps
  its handle in `state` and releases it in `despawn`. **`defer` cannot serve
  here** — correction 1 below.

**The drive.** Every actor registers one tick in its generated `ck_start` and
drains its own mailboxes. Nine generated fns in
`ck_load/src/desugar/drive.rs`, all ordinary CkLang:

```
ck_start  mmap → seat → install mailboxes → register → spawn → ck_arm
ck_beat   the handler, at the leaf's Fn(Region, Int) -> Int
ck_serve  is this instance still live?
ck_turn   DISARM → ck_drain → re-arm if the actor survived
```

Reentrancy is guarded **by construction**: while a handler runs its row is
disarmed, so the recurrence cannot pick it. A self-stopping handler leaves it
disarmed, which *is* the teardown.

**`ck_arm` is the last statement of `ck_start`** — the tick cannot fire before
the user's `spawn` body completes.

**The rows live in ONE program-wide table**, 64 rows × 56 B + a 16 B header =
**3600 B**, published as `ck_codegen::tick` and reported by `ckc sizes` as
a program-level line (`timer table (program-wide)`) — never inside an actor's
region, because an actor holds a *row*. A program with no tick site declares no
cell and pays nothing. `plan_actor.md` §1a carries the corrected formula.

**The interval** is `const tickInterval: Int` in `project.ck` — nanoseconds,
optional, **default 1 ms**, floor 100_000 ns (**E0605**). Read from the *entry*
project only and threaded into the desugar from `loader::load_unit`. It feeds
only the generated registration; hand-written `Floor::tick` calls pass their
own. 1 ms is chosen because timer slack is 50 µs and nanosleep overshoots by a
flat ~52 µs, so below ~500 µs a wall-clock assertion measures slack, not ticks.

**Mailboxes.** One per receive fn, typed to one message, depth = `concurrency N`
(default 4, cap 1024). A mailbox is a **`Slots` array, not a `Ring`** — the slot
word IS the arrival stamp and its **sign is the state** (`0` free, `s>0` filled,
`s<0` running). Selection is globally oldest stamp across the actor's mailboxes.

**`Ring` is retained deliberately and is no longer on the actor path** (owner,
2026-08-12). It is the teaching example of bounded storage meeting input of
unknown size. `Ring.ck`'s header is the lock; do not delete it as dead weight.

## What remains

**T14 — the drain. DONE** (owner ruling, 2026-08-12; merged `63f4f0df`).

**A drain services the messages RESIDENT when the tick begins. A message sent
during a drain lands in a slot and is serviced on the NEXT tick.**

The first attempt was briefed wrong and was rejected — it invented a "step
budget" and made `concurrency N` a limit that raises. **`concurrency N` is the
ring size: how many concurrent calls that receiver allows. It means nothing
else.** The ruling follows from the model, not from scheduler folklore:

- **Every size is calculable — the point of the language.** A drain that chases
  self-sends has a duration that depends on runtime data. Servicing the resident
  set makes it `resident × worst handler`, with `resident ≤ Σ concurrency N` —
  a number already declared and already in `ckc sizes`.
- **It invents no failure mode.** The ring cannot hold more than the ring, so
  `Σ concurrency N` as the loop's static bound **provably cannot be reached**;
  the loop can never raise. The ONE mailbox crash stays the declared one — all
  blocks in use and another call arrives, at `Slots::claim`.

The `while<1024>` is deleted with nothing in its place. It never guarded mailbox
size (a ring cannot hold that many) — it guarded self-send recursion, with a
number derived from nothing.

**Liveness is why the loop is not purely counted.** A handler may lawfully
`stop()` its own actor and `stop` munmaps the region, so the generated `ck_more`
asks `Supervisor::peek_base` BEFORE it asks the count.

`receive_recurs` now takes four ticks instead of one. The discriminating cell is
`actor_drain_defers_a_self_send_to_the_next_tick`: a CkLang program cannot
otherwise see this change — order, count and exit code are identical either way —
so it reads `Time::now()` at the first and last arrival and raises unless a tick
period elapsed. **Validated by falsification against the old build, where it
exits 101.**

**T15 — purity tiers. The classification half is landable; the dispatch half
waits on `await`.** The
classification half is real and cheap: `TouchCx::analyze`
(`ck_load/src/desugar/rewrite.rs`) takes `_spawn` and `_receives` and **ignores
both** — that IS the override, and running the existing `TouchProbe` over receive
bodies is a small change. Two things the spec assumes are not true here, both
checked rather than inferred:

1. **A `receive` cannot drop its receiver, so the tier is metadata, not a shape
   change.** A helper whose `takes_c` is false becomes a plain module-level `fn`
   (`desugar.rs`'s `emit_helper_trait` partition). A `receive` cannot: it is
   emitted as `impl Receive<T, M> { fn receive(c: T, …) }` and `ck_dispatch`
   calls it with the record. `c: T` IS the dispatch ABI.
2. **The reading tier needs `await`, NOT threads.** An earlier reading of this
   entry said the tier had "no substrate" because `SANCTIONED_OPCODES` has no
   `clone`, no `futex`, no thread primitive. That was the C/Rust playbook
   creeping in, and it is wrong. **The model already declares concurrent calls:**
   `concurrency(R)` is *how many concurrent calls a receiver allows*, and
   `concurrency(R) × block_size(R)` bytes are already reserved for them
   (`CLAUDE.md`, the actor model). The blocks exist. Threads would import the
   nondeterminism "no blocking, no waiting" refuses. What actually lets two calls
   overlap on one thread is **`await`** — a handler that suspends yields its
   block. `reports/actors/report.html` names the dependency itself: the receiver
   analysis is "load-bearing at T15, **and at whatever slice introduces
   `await`**".

So of D6's three tiers: *mutating/exclusive* is already true by construction;
*reading may overlap readers* becomes real when `await` lands, and the blocks it
needs are already reserved; *pure runs next tick, unordered* is a distinction
that mostly dissolves now that the drain defers every mid-drain send anyway.
**Land the classification — it is nearly free and it is the input `await` will
need. The dispatch half waits on `await`, not on a floor that grows threads.**

**T16 — the parked gates. DONE.** `scheduler_tick` was **rewritten** against the
per-actor tick (its kernel premise is dead; its thesis — "the recurrence is
MESSAGES ARRIVING" — is what the tick delivers) and runs as
`corpus_test_run/receive_recurs`. `dummy_supervisor` was **retired**: all four
surfaces it needs are retired by design, and where its coverage went is recorded
in `tests/corpus_parked/README.md`. `route` and `todo` stay, each with a reason
reproduced this session and pinned as cells.

Two corrections came out of it, both worth more than the slice:

- **`route`'s `trap.md` was wrong.** It declared "list patterns do not reach
  match-arm position". They do — **list-pattern arms need the comma arm
  separator**, and without it the parser reads `[x, ..rest]` as an index
  expression on the previous arm's value. That was the app's entire
  98-diagnostic cascade. The trap was honest when written (2026-08-11); the cell
  that spells the comma out, `tests/capability/list_cons_match_arm`, landed the
  NEXT DAY and nothing reconciled the two. Fixed in place, the app now emits
  **4** diagnostics — one missing stdlib fn (`String::from_chars`).
- **Both parked `trap.md` files are deleted.** `corpus_parked/` is swept by no
  gate, so they were an unreconciled third store beside the README and the
  matrix, and both had drifted. Reasons live in the README, facts live as cells.

**A raise escaping a `receive` handler was SWALLOWED — FIXED and merged
(`13327742`).** Found by the T14 probe, and the reason T14 was held rather than
reverted. An untrapped raise in a handler exited **0 with empty stderr** and the
actor was never driven again: the recurrence path `ck_beat` → `ck_serve` →
`ck_turn` → `ck_drain` → handler contains no entry boundary, and the entry
boundary was the only place a pending raise was read.

The fix is where control returns to the **emitted shell**, not in the generated
CkLang of `drive.rs` — and that distinction is the finding worth keeping:
`ck_turn`'s statements after `ck_drain(…)` are INSIDE the unwind and do not run,
which is the same fact as the missing re-arm. So the recurrence's arms
(`ck_codegen::tick_drive::emit_arms`) now land in a `settle` block running **the
same `raise::emit_crash_check` the entry wrapper's `Return` runs** — same cell,
same `CrashSink`, no second reporting mechanism. `CrashSink::None` programs emit
nothing and keep a byte-identical recurrence.

Before: `before`, empty stderr, exit 0. After: `before`,
`IterationBound::Exceeded: …` on stderr, **exit 101** — byte-for-byte the shape a
raise escaping `fn main` produces. **No pre-existing test was passing on a
swallowed raise**; all 130 cells and 124 corpus apps stayed green.

Side finding, pinned as `explicit_return_statement`: **codegen refuses the
explicit `return` statement** (`codegen: Unsupported`), and `ckc check` calls
such a program clean. Narrowed to `return 7;` with no trap and no actor
involved. It is why `tests/corpus/calc` — written on the `docs/errors.md`
boundary pattern — lives in the resolution-only corpus.

### Owed, not blocking

- **Two actors cannot message each other symmetrically.** Round-trip works
  (`records_04`). The cause is **send-routing, not typed refs**: the routing
  module is the first segment of the written payload head
  (`desugar/rewrite.rs` `send_payload_head`), and `ck_send_<Msg>` exists only in
  a page declaring an actor that receives it. A neutral page → E0301; the peer's
  page → E0601. A rewrite-pass question, not a language hole — the loader holds
  the whole-program receive set, the desugar just runs before it. Owner
  decision. Both shapes pinned: `actor_mutual_send_cycle.cktest`,
  `actor_shared_protocol_page.cktest` — read those, not this.
- **A never-stopping actor runs forever** — correct for a server, and gated only
  by a timeout probe for the reason above.
- **`ckc sizes`' call-stack region is hardcoded 0** (pre-existing).
- **Stdlib *body* resolution is still not run on the app path** — the one stage
  not computed for non-app files (92 ms → 237 ms if added).
  `tests/stdlib_type_clean.rs` covers the corpus stdlib.
- **A redundant `E0301` rides alongside `E0736`**, and the generated trait
  *declaration* drops a helper's `effect` clause while the impl keeps it. Both
  documented, both benign today.

## Corrections — assumptions deep in training that were WRONG here

Each cost real time this run. Do not re-derive them.

1. **`defer` is BLOCK-scoped, not lifetime-scoped.** It runs at the enclosing
   block's normal exit, in reverse order (`ck_lower/src/lower/raise_lower.rs`).
   A `defer` in `ck_start` fires the instant `ActorSpawn::spawn(c)` returns.
   D4's own wording ("deregistered in a `defer`") is wrong for actors;
   `plan_actor.md` §1b is right — handle in `state`, released in `despawn`.

2. **A version string does not identify a compiler.** `rust-toolchain.toml` pins
   nothing unless a **rustup proxy** reads it. Here `~/.cargo/bin` was absent
   from PATH, so `rustc` resolved to Arch's system package — which ignores the
   pin — and matched `1.97.1` by coincidence, so every guard passed. Arch's
   `1.97.1` and rustup's `1.97.1` are *different builds of the same commit*
   (different LLVM). This is the real cause of the "mysterious SIGSEGVs" earlier
   handoffs blamed on rustc 1.96.0 alone. The guard now proves the mechanism.

3. **A clean probe is not a clean result unless you confirm the edit took
   effect.** `ckc check` used to report a project "clean" while the stdlib it
   compiled against was destroyed. A probe adding a declaration to a copied
   `Floor.ck` read clean while that declaration was silently truncated — and the
   false finding reached the owner as a decision. Fixed and gated
   (`ck_driver/tests/stdlib_faults.rs`), but the habit stands: **verify the
   thing you changed is the thing being compiled.**

4. **Verifying a report's citations is not verifying its conclusion.** The
   phase-3 stop cited `Types.ck:68` and `plan_intrinsics.md` §2a accurately and
   its conclusion still did not follow — `Floor.ck` contradicted it two lines
   above the quoted line. When an agent reports a design-level impossibility,
   **re-derive the inference**, not just the quotes.

5. **"The type doesn't exist" usually means "the spelling doesn't exist."**
   `Ty::Fn` had always existed, had always been `unsizable`/`Opaque`, and was
   what a bare fn name already synthesized to. Only the surface syntax was
   missing. Look in the type model before declaring a design gap.

6. **Generated code must obey the language.** CkLang refuses unparenthesised
   same-precedence chaining (E0146). A `join(" + ")` in the desugar meant the
   compiler rejected source it had generated itself, capping actors at **two**
   receive fns. Use `sum_fold`. When you generate, generate legal CkLang.

7. **Codegen sees the whole program; the desugar does not.** `desugar_actors`
   runs per file during module discovery — it cannot number actor KINDS. Codegen
   links one object and numbers registration SITES. If you need a whole-program
   fact, that is where it lives. Never fake it with a page-local text scan —
   that was `build_pump`, now deleted and banned by arch rule **R10**.

8. **When something is missing, write CkLang.** The reflex to add a compound
   intrinsic, a codegen arm keyed on a stdlib name, a driver-settled fact table,
   or a `resolve(…) == "Name"` probe is the failure mode this project exists to
   refuse. `Tick.ck` is two one-line fns because the handle was chosen to be an
   address — that is what "the floor is tiny" buys.

9. **Do not invent language surface to unblock yourself.** A slice this run
   added a keyword without stopping and the owner had to ratify after the fact.
   If the fix needs new syntax, **stop and ask**.

## Method

- **One worktree per slice, off `actors`**, merged `--no-ff`, branch and
  worktree deleted on merge: `git worktree add .worktrees/actors-<task> -b
  actors-<task> actors`.
- **Two building agents maximum.** `jobs = 12` is pinned; the owner and other
  sessions share the machine. Never generate synthetic load.
- **Reproduce the IST before implementing.** Several "defects" this run were
  already fixed, and several confident claims died to a six-line probe.
- **Every brief carries a hard stop-condition** for design decisions, new
  language surface, and anything that would grow the compiler.
- **Verify the subtraction personally.** Grep the KILL-list; never trust the
  self-report. Watch for a lone threshold constant changing in an otherwise
  clean diff — that is a gate being widened to admit new code. Split the file
  instead; two were split this run rather than raising the cap.
- **Always add capability cells** (owner, 2026-08-12). They are the
  documentation the next agent reads instead of guessing, and `CELL_COUNT` is
  asserted from both sides, so adding cells forces the number in the same
  commit.

## Gates before landing anything

```
unset RUSTUP_TOOLCHAIN
./scripts/test.sh          # fmt + clippy -D warnings + cargo test --workspace
```

Baseline to beat: **1410 passed · 0 failed · 1 ignored, 0 clippy warnings**,
`CELL_COUNT` 130. **No LoC cap raised** — split the module. Report exact counts.

`ck_driver::actor_behavior_run::interface_spawn_body_dispatches_and_prints`
flakes under full-suite parallelism (Docker) and passes in isolation. If it and
only it fails, re-run it alone and say so.

**Proof standard:** a claim about what the compiler does is worth nothing
without the probe that produced it. Before writing "X does not work" into any
artifact, run the smallest program that shows it — and confirm your probe
compiled the thing you changed.
