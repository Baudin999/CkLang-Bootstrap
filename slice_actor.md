# slice_actor.md — the runbook for slice 9 (actors)

The orchestrate-ready implementation plan for **plan.md slice 9** (the last). Its
law is [`plan_actor.md`](plan_actor.md), whose Steps 0–6 are the **spine** and are
correctly anchored for the front end. This file **adds the three things the leaf
under-specifies**: the ~3400-LoC driver-side teardown, the `Test.ck` condemned half,
and the forbidden-probe arch-test. Paths relative to `src/rust/crates/`.

## Goal

The compiler stops knowing "actor" as a special shape: an actor is a `uniq` state
region + named `fn` slots (see `plan_actor.md` §1b — the owner's worked example).
Delete the slot keywords, the `SpawnExpr`, and the `*_facts` name-probes. The
scheduler is a **tick-driven actor**.

## Owner decisions

1. **Actor grain — RESOLVED: `Floor.tick`, cycle deleted** (owner, 2026-07-10). The
   single-threaded event loop is `setInterval`-style; **there is no scheduler
   `cycle` / `step` / loop-head.** `Clock::tick(handler, ms)` registers `handler`
   (inlined, never a function pointer) to fire every interval; `Floor.tick` bottoms
   out in a `clock_*`/`nano*` syscall (added to `Floor.ck` in slice 1). This makes
   Step 5 a scheduler **redesign** (cycle/step/router → tick-driven actor), not the
   "pure re-home" the leaf's reduction budget implies.
2. **`receive` binder — RESOLVED: generic-arg form kept, `receive` stays a
   keyword** (owner, 2026-07-21). The parameter form `fn receive(msg: T)` is
   REJECTED (it is overloading — two bodies at one path keyed by argument type,
   which `plan_coherence.md` forbids); the `<Msg>` type-argument is the sanctioned
   dispatch key. Because `<Msg>` is a generic-*argument* (union-capable) and the
   parser is text-less, `receive` cannot route through the ordinary `fn` grammar,
   so it keeps its keyword + `ReceiveSlot` node + `parse_generic_args` binder,
   with an optional leading `fn` for a uniform surface.

## Depends on

- **Slice 1 (intrinsics)** — hard. The `intrinsic.<opcode>` surface, the closed-
  registry arch-test, and the **condemned-entry allow-list** land first; this
  slice's `Supervisor::*` and `Test::*` forms are re-homed as ordinary registry
  leaves *in that allow-list*, then ratcheted out here. `Floor.tick` is added to
  `Floor.ck` in slice 1.
- **Slice 4 (values_02 §2 bounded types)** — hard for the ring-fence memory
  calculation (§1a); **spec-only until `String<N>`/`List<T,N>` give each `sizeof`
  its bound.** The tight `transient(H)` analysis over `while<N>` bodies is an
  unsolved sub-problem (`plan_actor` §1a) — deferred, recorded.
- **Not** a hard dependency on traits/operators for the machinery teardown.

## The front-end spine (from `plan_actor.md`, anchors verified)

**FINAL front-end KILL-list (owner, 2026-07-21):** only `despawn` + `http`
keywords + their `Despawn`/`Http` `SyntaxKind` tokens + `DespawnSlot`/`HttpSlot`
slot nodes + `parse_despawn_slot`/`parse_http_slot`/`parse_actor_method_slot`
die. **`spawn` and `receive` keywords SURVIVE**, as do `SpawnSlot`/`ReceiveSlot`,
`parse_spawn_slot`/`parse_receive_slot`, and the whole `SpawnExpr` pipeline —
`spawn`'s de-keywording + `SpawnExpr` deletion are bundled with the spawn-kernel
slice. Both `spawn` and `receive` gain an optional-`fn` prefix.

- **Step 0 — `uses` is ALREADY deleted.** Confirm and skip.
- **Step 2 (DONE) — de-keyword `despawn`/`http` only.** Delete `despawn`/`http`
  keywords + `SyntaxKind`s; the body loop (`try_parse_actor_member`) routes
  `Spawn`/`Receive` (bare or after `fn`) to `parse_spawn_slot`/`parse_receive_slot`
  and `fn despawn`/`fn http` to `parse_fn_decl`; delete `parse_actor_method_slot`
  and the `Despawn`/`Http` slot `SyntaxKind`s. `despawn`/`http` are recognized
  by name at the accessor (`ck_syntax::ast::actors`, which threads `src`).
- **Step 3 — `SpawnExpr` deferred** (bundled with the spawn kernel), not this
  slice. Left as-is.
- **Step 4 (DONE) — recognize `despawn`/`http` by name (resolver/accessor).**
  E0306 anchors on the `Spawn` token (spawn) / name `Ident` (despawn); E0737 keyed
  on the receive message type is unchanged.

## The deep cut the leaf omits — driver-side synthesis + name-probes (~3400 LoC)

`plan_actor` §6 attributes name-probing to the `ck_lower/lower/*_facts.rs` structs,
but those are inert data carriers. The actual `interner.intern("Supervisor")` /
`lookup("dispatch")` **hand-synthesis** lives in `ck_driver/src/compile/`. **KILL
anchors:**

- **`supervisor.rs` (781 LoC):** `supervisor_wiring` name-probes
  `Supervisor::{run,dispatch,adopt,evict,raise_word}` (`:117–143`); `entry_body`
  hand-builds the actor `ck_entry` Floor IR (`:760–781`). Its own header says
  "⚠ NOT CORRECT (architecture) … STILL NEEDS TO BE BUILT" (`:1–7`) — the target is
  `Bootstrap.ck` source.
- **`kernel.rs` (540 LoC):** `kernel_wiring` probes `Scheduler::{run,step,cycle,
  bad_tag}` (`:87–100`) + `Mailbox::install`/`Clock::install` (`:129–130`);
  synthesizes `router_body` (`:208`) and `kernel_behavior` (`:364`). **The `cycle`/
  `step`/`router` synthesis is deleted** (grain decision 1) and re-expressed as the
  tick-driven `Scheduler.ck` actor.
- **`receive.rs` (802 LoC):** hoists `receive` bodies into the two-word
  `(state_region, msg_word)` ABI and builds the `ReceiveDispatch` tag→handler table
  (`:85–111`) — folds to the resolver's static receive-set (Step 4) + a tag →
  **direct-call** match (no fn pointer).
- **`state.rs` (298) / `state_probe.rs` (571):** state-layout probing — data the
  resolver already computes off the `state` block; the driver channel goes.
- **`testfloor.rs` (412):** the `Test::{arm,head,entries,disarm}` wiring
  (`:60–100`) — the **Test.ck condemned half** (below).
- **`ck_lower/lower/{scheduler,supervisor,state}_facts.rs` + their `*_lower.rs`
  siblings:** delete; recognition moves into the one intrinsic registry
  (`ck_resolve/intrinsics.rs`), then ratchets out (Step 6).

## The Test.ck condemned half (absent from the leaf)

`plan_intrinsics` §3 assigns **both** `Supervisor::*` **and** `Test::arm/head/
entries/disarm` to this slice. The Test cell folds by the identical argument — a
mutable persistent word is `state`. KILL: `testfloor.rs:60–100`,
`ck_lower/lower/test_facts.rs` + `test_lower.rs` + `test_cell.rs`; re-express
`Test.ck:126–138` over ordinary `state` reads/writes. The test floor is **not**
special (`plan_intrinsics` §3).

## ADD to the `.ck` spec files

- **Rewrite `Scheduler.ck`** from the cycle/step/router back-edge to a **tick-driven
  actor** (grain decision 1): an ordinary actor whose ticks arrive as messages;
  `Floor.tick` is its one grain (already added to `Floor.ck` in slice 1).
- The four `Supervisor` forms and the Test forms become ordinary `state`/direct-call
  CkLang (Step 6), not intrinsics.

## Steps 5–6 (from the leaf, extended)

- **Step 5 — fold the fact channels away + redesign the scheduler.** Delete the
  three `*_facts` modules and the driver synthesis above; the scheduler recurrence
  becomes the `Floor.tick` leaf; `Supervisor`/`Test` forms become ordinary registry
  leaves (allow-listed from slice 1) pending Step 6.
- **Step 6 — retire the `Supervisor`/`Test` intrinsics (strictly last, NO LC8
  gate).** `dispatch` → a static tag → **direct-call** match (receive set is
  statically known; no fn pointers). `adopt`/`evict`/`raise_word` and the Test cell
  → ordinary `state` reads/writes. End state: zero `= intrinsic` in `Supervisor.ck`/
  `Test.ck`; the floor is `Floor.ck`'s syscall + memory-op leaves + the one `tick` grain.

## Arch-test (mandatory, error-level — does NOT exist today)

A **forbidden-`resolve()==Name` / `intern("Module")`-probe check** in
`ck_driver/tests/architecture/main.rs`, so the fact-table name-probe pattern cannot
grow back (`plan_actor` reduction-budget item 2). Complements slice 1's
`intrinsic.*`-confined-to-`Floor.ck` test.

## KILL (Rust shrink — the subtraction)

Five slot keywords + `SyntaxKind`s; `parse_*_slot` + `SpawnExpr` (8 crates);
`ck_driver/src/compile/{supervisor,kernel,receive,state,state_probe,testfloor}.rs`
synthesis/name-probes; `ck_lower/lower/{scheduler,supervisor,state,test}_facts.rs` +
`*_lower.rs` + `test_cell.rs`. The resolver shrinks to name recognition (Step 4).
Net: the only actor-specific Rust left is the resolver's closed-name recognition and
the one `tick` grain.

## Definition of done (per `plan_execution.md` §6)

The compiler holds no actor runtime logic; `Scheduler.ck` is a tick-driven actor
(no cycle/step/router); `SpawnExpr` and the `*_facts` channels are gone (dead-code
gate green); zero `= intrinsic` in `Supervisor.ck`/`Test.ck`; the forbidden-probe
arch-test is present, error-level, passing; the corpus `*_run.rs` gates (actor
spawns, message dispatches, the scheduler ticks and drains) pass end-to-end.
