# Substrate & supervisor

> **⚠ SUPERSEDED IN PART (post-FS8).** Written in the `ck_rt` era. `ck_rt` (the Rust runtime library) was **deleted at FS8**: there is **zero Rust in the binary** — the floor is CkLang stdlib units (`Supervisor.ck`, `Meta.ck`, `Arena.ck`, …) lowered to a freestanding Alpine ELF, and **Rust is only the compiler**. The **Supervisor is the root actor** (not a `run` protocol/mechanism), the **Mailbox is the floor ring**, and the boot entry belongs in `Bootstrap.ck` **source** (a driver-hand-synthesized Floor-IR entry is drift). Read any "the floor library is `ck_rt`", "links against `ck_rt`", or `ck_rt_*`-as-live-floor below as the CkLang floor over raw syscalls (host-side wire decoding now lives in `ck_wire`). Current model: [runtime.md](../../runtime.md) §"Bootstrap reality vs. destination" and [bootstrap.md](../../bootstrap.md).

| | |
|---|---|
| **Phase** | A — the smallest semantic vertical (orders 5–6) |
| **Order** | 5 |
| **Status** | ⏳ in progress — **5a landed** (single-actor compiled lifecycle); 5b owns arena-reclaim + `RuntimeState` + two-actor |
| **Depends on** | [F4 — Meta-stream wire](F4-meta-stream-wire.md) (`emit_meta_event` exists); [F2 — Cranelift backend](../lowering/F2-cranelift-backend.md) (binaries link `ck_rt`) |
| **Front-end prerequisite** | `actor`-declaration name resolution only (already landed) |
| **Landed-mechanics doc** | [04-the-floor.md](04-the-floor.md) (5a recorded; 5b appends) |

The first semantic slice: the floor library's **substrate** — supervisor, single carrier with a shared event loop, per-actor arenas — becomes real content. Every compiled binary statically links `ck_rt`; the binary's entry point boots the supervisor and runs whatever was compiled in. This slice lands the substrate as **library content executed by a compiled binary inside the [`ck` container](F3-container-scaffold.md)** — no REPL, no tree-walker (both retired 2026-05-28; see [README](README.md#why-this-shape-2026-05-28-reframe) and [[project_cranelift_container_runtime]]).

## Goal

The compiled binary's entry point boots a **root supervisor** on a single carrier with a shared event loop. The supervisor spawns an `Ephemeral` child into **its own arena**, runs the child's behavior to completion, emits the lifecycle meta events (`ActorSpawned` → `ActorDespawned`) through F4's `emit_meta_event`, and **reclaims the arena on stop** (whole-arena free, [no GC](../../principles.md)). The first child behavior is trivial — it returns immediately. This is the smallest vertical that proves *a real actor lifecycle is observable end to end inside the container*, with no-GC teardown inspected via `RuntimeState`.

What spawns the child is determined by the compiled binary's content:

- For an *application* binary (`ckc run main.ck`): the supervisor auto-spawns the user's declared `Main` actor when the binary boots.
- For a *test* binary (`ck test`, lands at order 6): the supervisor spawns the test-runner actor, which loads the `test fn` body the lowering compiled in.
- At order 5 itself, the gating fixture is a tiny purpose-built binary that spawns one do-nothing actor and exits.

This slice builds the **spawn mechanism**, not the user-facing `Type::spawn()` return surface ([actor lifetime](../../actors.md#actor-lifetime)) — that stays deferred to order 13.

## Gating fixture

A purpose-built fixture binary spawns one do-nothing actor at boot, the substrate emits `ActorSpawned` → `ActorDespawned { reason: Normal }`, then the binary exits. The container runs the binary; the host streams the meta-event file (F4) and asserts both events are present in order. A second test binary spawns *two* actors sequentially — the meta stream shows two `ActorSpawned`/`ActorDespawned` pairs; `RuntimeState` (also written to the meta-stream file at exit) shows the first actor's arena was reclaimed before the second was spawned (no leak).

## Front-end prerequisite

`actor`-declaration name resolution only — already landed. The N-layer makes actor names globally unique ([N-layer](../04-name-resolution.md) / E0501-family), so the binary's auto-spawned `Main` (or the fixture's explicit spawn) resolves to an `actor` decl at compile time or is a compile error. The behavior body it runs starts trivial (no expression evaluation yet — that is [order 6](R1-executor-core.md)).

## Scope

- **In:** the floor library (`ck_rt`) gains: the root supervisor actor; single carrier + shared event loop (one thread, run-to-completion, no preemption); `Ephemeral` child spawn primitive; a **safe** per-actor arena (bootstrap stand-in); arena reclaim on stop; the minimal `MetaEvent` emissions (`ActorSpawned` / `ActorDespawned` / `MessageSent` / `MessageReceived`) via F4's `emit_meta_event`; and a minimal `RuntimeState` (live-actor set + arena high-water, enough to observe reclaim) flushed at binary exit. The compiled binary's entry point is updated to boot the supervisor.
- **Out:** evaluating expressions in a behavior ([order 6](R1-executor-core.md)); multi-actor `send` / `receive` between user actors (order 14); supervisor **restart** and the full lifetime model (`Singleton` / `Bound`, order 13); the user-facing `spawn` return shape ([actor lifetime](../../actors.md#actor-lifetime)); the real page-map arena and any `unsafe` (deferred); multi-carrier / work-stealing (order 15); the `ArenaReclaimed` meta event (proposed, co-lands with M7 — reclaim is observed here via `RuntimeState`, not a meta event).

## 5a / 5b split

This order ships in two slices:

- **5a (landed)** — the **single-actor compiled lifecycle**. `ckc run` on a file
  declaring `actor Main` (no `fn main`) synthesizes an entry that boots the root
  supervisor, spawns `Main` as an `Ephemeral` child with a trivial behavior, and
  emits `ActorSpawned` (root) → `ActorSpawned` (`Main`, parented to root) →
  `ActorDespawned { Normal }` through F4's file wire, then exits 0. The spawn
  body is **not** evaluated (behavior evaluation is a later order). The
  as-built mechanics are recorded in [04-the-floor.md](04-the-floor.md).
  - **Closure-routed run (landed).** `ckc run <dir>` treats a *directory* as a
    project closure (app + injected stdlib, **L6**) rather than one file: it
    loads through `ck_load::load_project` and runs the same cross-module
    front-end cascade the corpus `trap.md` harness uses
    (`ck_driver::compile::compile_project_object`), so a stdlib effect such as
    `Log` resolves across modules. A clean closure then emits the **app's**
    entry `actor` (the stdlib's own actors are skipped) through the identical
    `emit_actor_object` path above. The stdlib root resolves from `--stdlib
    <path>`, else `$CK_STDLIB`, else the repo `tests/corpus/stdlib` located
    beside the `ckc` executable (a bootstrap default; real stdlib packaging is a
    later concern). `ckc run <file>.ck` is unchanged — the single-file `main` and
    single-file actor paths still apply. The spawn body is still not executed,
    so a program that logs (e.g. `helloWorld`) prints nothing yet; the
    "hello, world" line lands when behavior execution + effect dispatch + the
    native leaf land. Gated by `ck_driver/tests/closure_run.rs`
    (`closure_actor_lifecycle`, `hello_world_runs_main_lifecycle_through_the_closure`).
- **5b (next)** — **arena-reclaim accounting + `RuntimeState` flush + the
  two-actor fixture**: the real per-actor arena footprint and whole-arena free on
  stop, the `RuntimeState` (live set + high-water) flushed to the meta-stream
  file at exit, and the sequential two-actor binary that proves the first actor's
  arena was reclaimed before the second spawned (no leak).

## Design anchors

- **The floor's vocabulary** ([runtime.md](../../runtime.md#the-floors-vocabulary)): an actor is *arena + stack + mailbox + state + behavior*; the supervisor sits in the supervision-tree column. This slice instantiates exactly that noun set, minimally.
- **The floor's two interfaces** ([runtime.md](../../runtime.md#the-floors-two-interfaces)): the scheduler / allocator / transport push their bottom-most events as **upcalls** into the meta stream. This slice wires the first upcalls (spawn / stop / arena reclaim / message).
- **Bootstrap reality** ([runtime.md](../../runtime.md#bootstrap-reality-vs-destination)): the floor is Rust today; design its interface *as if it were already CkLang*, so the eventual self-hosted swap changes only the implementation language, never the layer boundary.

## Locked stance

- **The floor is CkLang stdlib units, not a Rust library.** Post-FS8 the floor is `Supervisor.ck` / `Meta.ck` / `Arena.ck` / … lowered HIR→Floor IR→Cranelift into the one freestanding Alpine ELF — the **Supervisor is the root actor**, the **Mailbox is the floor ring** (a Region, not an actor), and only raw syscalls are native. (As written below this slice grew `ck_rt`'s content; read that as the CkLang floor — `ck_rt` was deleted at FS8.)
- **`Main` auto-spawns at binary boot.** No interactive shell, no `spawn <Name>` command — the binary IS the application. `ckc run main.ck` produces a binary whose entry point boots the supervisor, which immediately spawns the user's declared `Main` actor. For the order 5 gating fixture, the binary's "Main" is a synthetic do-nothing actor compiled in by the fixture's lowering.
