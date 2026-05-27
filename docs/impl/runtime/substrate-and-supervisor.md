# Substrate & supervisor

| | |
|---|---|
| **Phase** | A — the floor substrate (order 1): a live actor system |
| **Order** | 1 (first runtime slice) |
| **Status** | ⬜ not started, design locked |
| **Depends on** | — (first runtime slice) |
| **Front-end prerequisite** | `actor`-declaration name resolution only (already landed) |
| **Landed-mechanics doc** | `03-the-floor.md` (written when this slice lands) |

The first slice of the [floor-first cascade](README.md#the-slice-cascade): the smallest *actor substrate* that can boot, spawn one actor, run its behavior, and reclaim its arena on stop — emitting a [`MetaStream`](../../meta-substrate.md) the [test harness](../../compiler-level-testing.md) can assert on. Every later slice widens what a behavior can do, or thickens this floor.

## Goal

`ck --interactive` boots a **root supervisor** on a single carrier with a shared event loop. A REPL command `spawn <Name>` sends a spawn message to the supervisor; the supervisor spawns an `Ephemeral` child into **its own arena**, runs the child's behavior to completion, emits the lifecycle meta events (`ActorSpawned` → `ActorDespawned`), and **reclaims the arena on stop** (whole-arena free, [no GC](../../principles.md)). The first child behavior is trivial — it returns immediately. This is deliberately the smallest vertical that proves *a real actor lifecycle is observable end to end*, with no-GC teardown inspected via `RuntimeState` (the `ArenaReclaimed` *meta event* is [proposed](../runtime-testing/runtime-inspection.md), co-landing with M7 — **not** invented here).

This slice builds the **spawn mechanism**, not the user-facing `Type::spawn()` return surface ([todo #1](../../../todo.md)) — that stays deferred (see [README · locked sub-decisions](README.md#locked-sub-decisions-2026-05-27)).

## Gating fixture

Spawn a do-nothing actor; the meta stream shows `ActorSpawned` → `ActorDespawned { reason: Normal }`. A second `spawn` reuses the substrate cleanly (fresh actor id; `RuntimeState` shows the prior actor's arena reclaimed — no leak). The `spawn` command itself is the first real `MessageSent` / `MessageReceived` pair (REPL → supervisor mailbox).

## Front-end prerequisite

`actor`-declaration name resolution only — already landed. The N-layer makes actor names globally unique ([N-layer](../04-name-resolution.md) / E0501-family), so `spawn <Name>` resolves a name to an `actor` decl or is a compile error. The behavior body it runs starts trivial (no expression evaluation yet — that is [order 2](R1-executor-core.md)).

## Scope

- **In:** `ck --interactive` entry; the root supervisor actor; single carrier + shared event loop (one thread, run-to-completion, no preemption); `spawn <Name>` as a message to the supervisor; `Ephemeral` child spawn; a **safe** per-actor arena (bootstrap stand-in); arena reclaim on stop; the minimal `MetaStream` events (`ActorSpawned` / `ActorDespawned` / `MessageSent` / `MessageReceived`) and a minimal `RuntimeState` (live-actor set + arena high-water, enough to observe reclaim).
- **Out:** evaluating expressions in a behavior ([order 2](R1-executor-core.md)); multi-actor `send` / `receive` between user actors (order 10); supervisor **restart** and the full lifetime model (`Singleton` / `Bound`, order 9); the user-facing `spawn` return shape ([todo #1](../../../todo.md)); the real page-map arena and any `unsafe` (deferred — see decision 4); multi-carrier / work-stealing (order 10); the `ArenaReclaimed` meta event (proposed, co-lands with M7 — reclaim is observed here via `RuntimeState`, not a meta event).

## Design anchors

- **The floor's vocabulary** ([runtime.md](../../runtime.md#the-floors-vocabulary)): an actor is *arena + stack + mailbox + state + behavior*; the supervisor sits in the supervision-tree column. This slice instantiates exactly that noun set, minimally.
- **The floor's two interfaces** ([runtime.md](../../runtime.md#the-floors-two-interfaces)): the scheduler / allocator / transport push their bottom-most events as **upcalls** into the meta stream. This slice wires the first upcalls (spawn / stop / arena reclaim / message).
- **Bootstrap reality** ([runtime.md](../../runtime.md#bootstrap-reality-vs-destination)): the floor is Rust today; design its interface *as if it were already CkLang*, so the eventual self-hosted swap changes only the implementation language, never the layer boundary.

## Open questions / to refine

- **Crate boundary.** Does the floor (supervisor + scheduler + carrier + arena) live in a new crate (e.g. `ck_rt`) with `ck_eval` reserved for behavior evaluation (order 2), or start folded together and split when the seam is clear? (Slice test-runner-first: simplest place first, abstract outward.)
- **REPL surface.** Minimal command grammar for the interactive shell (`spawn <Name>`, observe stream, quit). Is the meta stream printed live, or queried after?
- **`Main` auto-spawn vs explicit.** Decision 2 says "running an app" auto-spawns `Main`; the interactive shell spawns explicitly. This slice only needs explicit `spawn <Name>`; the auto-spawn-on-run path can be a thin follow-up.
- _(refine here)_
