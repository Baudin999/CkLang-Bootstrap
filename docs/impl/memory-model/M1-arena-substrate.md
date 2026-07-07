# M1 — Arena substrate

> **⚠ SUPERSEDED IN PART (post-FS8).** Written in the `ck_rt` era. `ck_rt` (the Rust runtime library) was **deleted at FS8**: there is **zero Rust in the binary** — the floor is CkLang stdlib units (`Supervisor.ck`, `Meta.ck`, `Arena.ck`, …) lowered to a freestanding Alpine ELF, and **Rust is only the compiler**. The **Supervisor is the root actor** (not a `run` protocol/mechanism), the **Mailbox is the floor ring**, and the boot entry belongs in `Bootstrap.ck` **source** (a driver-hand-synthesized Floor-IR entry is drift). The per-actor bump-arena mechanism (`ArenaHighWater` / `ArenaReclaimed`, whole-arena free on stop) is still current; read any "the floor library is `ck_rt`", "links against `ck_rt`", or `ck_rt_*`-as-live-floor below (e.g. `ck_rt::arena` / `ck_rt_run_actor` / `ck_rt::entry::ck_rt_alloc`) as the CkLang floor over raw syscalls (host-side wire decoding now lives in `ck_wire`). Current model: [runtime.md](../../runtime.md) §"Bootstrap reality vs. destination" and [bootstrap.md](../../bootstrap.md).

| | |
|---|---|
| **Pillar** | [arenas.md](arenas.md) |
| **Status** | 🟡 **single-actor substrate landed early** (slice M-start, ahead of R8, per owner directive); full M1 (compiler-computed sizing) ⬜. Design locked: [no GC](../../principles.md#no-gc) |
| **Depends on** | — (the foundation slice) |
| **Co-lands with** | runtime [R8 — the floor](../runtime/R8-the-floor.md) **extends** it to multi-actor + `send` transport (was: co-lands) |
| **Global slice #** | M-start (single-actor beginning) |

The substrate everything else stands on: an **arena per actor** — the hard
boundary around that actor's [static frame layouts](arenas.md#static-frame-layout-not-a-heap)
— reclaimed whole when the actor dies. Implements the committed
[no-GC](../../principles.md#no-gc) stance. Part of the
[memory-model cascade](README.md#the-slice-cascade).

## Goal

One arena boundary per actor; the compiler computes the frame layout inside it
(fixed `(offset, size)` slots, no surface allocator — a bump cursor only where an
allocation count is data-dependent within a bound); actor death drops the arena
in one operation (no per-object free, no tracing). The runtime floor lays out and
frees *through* this.

## Gating fixture

**Landed (real):** `ck_driver/tests/arena_reclaim_run.rs` runs the real
`tests/corpus/greeter` app — an actor that bump-allocates during its lifetime
(`"Hi, " + name`) — and asserts on the meta stream that (a) `ArenaHighWater` is
`> 0` (it really allocated; greeter's observed peak is `9` bytes) and (b)
`ArenaReclaimed` fires for that actor on despawn — the no-leak-across-a-spawn/death
cycle invariant, now verifiable directly off the two arena
[observability](determinism-and-observability.md) events (no allocator-level
back-door needed). The lifecycle goldens (`actor_lifecycle`, `closure_run`, …)
additionally assert both events appear for every actor, with `bytes = 0` for the
empty-spawn actors that allocate nothing.

## Mechanism status

Design-locked: [no GC](../../principles.md#no-gc) and per-actor lifetime
([types.md · actor-bounded resources](../../types.md#actor-bounded-resources)).
The full arena-layout machinery and the `send` transport are **one big-bang** at
the floor ([runtime.md · the native floor](../../runtime.md#the-native-floor)) —
but the **single-actor substrate landed early**, ahead of that big-bang: the
compiled floor already owns one actor's arena for its lifetime
(`ck_rt::arena` + `ck_rt_run_actor`), so [R8](../runtime/R8-the-floor.md) now
*extends* this to multi-actor + `send` rather than introducing it.

## Coupling note

**Landed early (slice M-start, 2026-07-01).** The single-actor arena substrate
shipped *ahead* of R8, at the project owner's directive, because the compiled
floor already boots / runs / reclaims one actor (`ck_rt_run_actor`) even though
the general multi-actor floor (R8) is still 🚫 (blocked on the `spawn` return
surface, [actor lifetime](../../actors.md#actor-lifetime)). So there **is** already an actor to own an
arena for its lifetime. **R8 extends** this substrate to multi-actor + the `send`
transport (what crosses an arena boundary — [M4](M4-ownership-checker.md)); it no
longer *introduces* the arena.

What landed here: `ck_rt::entry::ck_rt_alloc(n) -> *mut u8` — the same C-ABI leaf
codegen composes with `memcpy` for String concat (and Phase 2 reuses for records /
collections) — is now backed by the running actor's **per-actor bump arena**
(`ck_rt::arena`), installed for the behavior's span and **reclaimed wholesale on
despawn** (one drop, no per-object free). Two closed `MetaEvent` variants report
it honestly at despawn: `ArenaHighWater { actor, bytes }` (the measured peak) and
`ArenaReclaimed { actor }` (the reclaim) — the *no-leak-across-a-spawn/death-cycle*
invariant, gated by `ck_driver/tests/arena_reclaim_run.rs`. The prior interim host
`std::alloc` leaf survives only as the fallback for the not-yet-arena-backed bare
`fn main` path; a later slice retires that too.

**Still deferred to later slices:** compiler-computed arena **sizing** from
reachable bounded types (the rest of full M1; the backing here is a fixed-default
growable block-chain below the boundary); arena-relative handles + replay
stability ([M7](M7-determinism-observability.md) / R12); the state-region /
call-stack split ([M2](M2-scratch-arena.md)); the OOM upcall on bound-exceed
([R11](../runtime/R11-oom-panic-upcall.md)); and the capability move rules for
what crosses arenas ([M4](M4-ownership-checker.md) / R8).

## Scope

- **In:** the arena boundary, per-actor static frame layout, whole-arena discard
  on death, the layout/free interface the floor calls.
- **Out:** the state/stack split ([M2](M2-scratch-arena.md)); arena-relative handles +
  determinism ([M7](M7-determinism-observability.md)); the capability rules for
  what crosses arenas ([M4](M4-ownership-checker.md)).

## Open questions / to refine

- Growth strategy (chained blocks vs. realloc) and large-object handling — see
  [arenas.md](arenas.md#large-objects-and-growth).
- Exact split of work landed here vs. inside the R8 big-bang.
