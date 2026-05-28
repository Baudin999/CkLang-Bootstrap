# Runtime implementation

The `docs/impl/runtime/*` docs describe the **executor** — the engine that turns a type-checked program into behavior and into a [`MetaStream`](../../meta-substrate.md). The contract it implements is [`../../runtime.md`](../../runtime.md) (one actor semantics, plural lowerings, the native floor); this directory is the mechanics, built one slice at a time per [../slices.md](../slices.md).

It is built **floor-first and test-runner-first**. The first slice that lands is the smallest *actor substrate* that can spawn one actor, run its behavior, and reclaim its arena on stop — emitting a [`MetaStream`](../../meta-substrate.md) the test harness can assert on. The second slice makes that behavior *run a `test fn`*. Every later slice widens what a behavior can do, or thickens the floor beneath it. The organizing goal is to reach a test executing **as an actor** in the fewest slices and to grow a real test corpus from there.

## Why floor-first (re-sliced 2026-05-27)

The earlier plan was *executor-first*: a standalone tree-walker (the old `R1`) landed first, and the floor — supervisor, arenas, carrier — was deferred to the old `R8`, marked blocked. That ordering has been **inverted**. The reasons:

- **Everything that runs in CkLang is an actor.** A standalone tree-walker is a construct the language does not have — it would "pretend actors don't exist, then bolt the floor on later," producing a throwaway stage we'd have to reconcile. Building the real substrate first is truer to *one actor semantics* ([runtime.md](../../runtime.md#one-semantics-plural-lowerings)) and *turtles all the way down* ([principles.md](../../principles.md#turtles-all-the-way-down)).
- **The supervisor is load-bearing, not an add-on.** [runtime.md](../../runtime.md#the-floors-two-interfaces) already routes the floor's upcalls into the *meta-supervisor's mailbox*. A root supervisor that owns every actor is the thing the floor was always going to need — and it buys **deterministic teardown as an observable fact**: each actor gets an arena, the lifecycle is observable in v1 (`ActorDespawned { reason }`), and reclamation — whole-arena free on stop, [no GC](../../principles.md) — is inspected via `RuntimeState`. (`ArenaReclaimed` as a *meta event* is [proposed](../runtime-testing/runtime-inspection.md), co-landing with the memory-model M7 slice — **not** invented here; see the [runtime-testing](../runtime-testing/README.md) discipline.) The no-GC memory model is visible from slice one.
- **The old `R8` blocker does not bite the substrate.** The old block was [todo #1](../../../todo.md) — the *user-facing* `Type::spawn()` return shape (`Future<T>` / `Singleton` enforcement / `Bound` coupling). The substrate spawns via a **runtime-internal mechanism** (the supervisor spawns a child; no handle is returned to user code), so that design question stays deferred and the substrate is *not* blocked. Transport is already locked (`Mailbox`, [todo #2](../../../todo.md)).

### Locked sub-decisions (2026-05-27)

1. **Spawn mechanism only.** We build the supervisor's spawn/track/reclaim mechanism; the user-facing `Type::spawn()` return shape ([todo #1](../../../todo.md)) stays deferred to the type-system work and a later slice.
2. **`ck --interactive` boots the universal root supervisor** that *every* actor — including `Main` — lives under. "Running" an application = boot the substrate, which then auto-spawns `Main`. In the interactive shell we spawn it ourselves with `spawn Main`. `spawn <Name>` resolves against the **globally-unique actor name** (the same uniqueness law as effects, [N-layer](../04-name-resolution.md) / E0501-family) — so it always resolves or is a compile error.
3. **Single carrier, one thread, shared event loop, run-to-completion.** No preemption, no work-stealing, no multi-carrier. Multi-threading is deferred to the as-if / multi-carrier slice.
4. **Safe Rust arena as a bootstrap stand-in.** The real page-map / raw-typed-storage intrinsics ([runtime.md · irreducible intrinsics](../../runtime.md#the-irreducible-intrinsics)) — and any `unsafe` — are deferred to the self-hosted-floor path. The workspace `unsafe_code = "forbid"` gate stays intact; when real memory regions are genuinely needed, that becomes a narrowly-scoped, justified allow-list entry, decided deliberately. The destination is **our own runtime**; the safe arena is explicitly a stand-in on a tracked path there, not a permanent choice.

## Still test-runner-first

[compiler-level-testing.md](../../compiler-level-testing.md) already specifies the harness, `trap`, the four validators, and the failure-report surface, and the `.cktest` harness has shipped since slice 1 — it injects `Tokens`, `Cst`, `Ast` by parameter type. Two injectable artifacts in its DI surface are marked *post-interpret* and do not yet exist: `MetaStream` and `RuntimeState`. **The runtime is the missing engine that makes those two artifacts real.** The first floor slice makes `MetaStream` real (actor lifecycle + arena events); the test-actor slice closes the [context triangle](../../principles.md#the-context-triangle-header-test-meta) (header + test + meta) and the corpus starts accumulating. Every later slice is then exercised by the corpus the earlier slices made writable.

## The ordering is forced

The slices land in sequence, and the sequence is a dependency chain, not a preference. **Two nested rules** govern it:

1. **Substrate before behavior.** Nothing runs except as an actor; an actor needs a supervisor to spawn it, an arena to run in, and a carrier to be scheduled on. So the substrate (supervisor + arena + carrier + spawn + reclaim) is slice 1 — there is no "run a function" that is not "run an actor's behavior."
2. **Front-end before behavior content.** The interpreter runs on type-checked HIR (see [../README.md](../README.md) pipeline). A behavior may only evaluate constructs the front-end already produces typed HIR for — that would otherwise run ahead of soundness. So behavior richness widens in lockstep with name-resolution + type-check, never behind.

> **Bootstrap-branch note.** `master` is building, in parallel, both the type checker (`ck_types`) **and the CST→HIR lowering** — the pass that produces the *expression-level* HIR. Today's `ck_hir` is item/symbol-level only (modules, fns, effects, symbols, scopes); the expression/statement tree a behavior evaluates does not exist yet and is the lowering's output. The owned tree is a **Core-Erlang-style** "how it runs" view (lowering chosen for the Erlang lineage): spanned `Expr`/`Stmt`/`Pat`/`Lit`, dense per-body `ExprId`, resolutions attached on reference nodes, and types in a node-id-keyed side-table (the `TypeckResults` pattern — tree immutable after lowering, the checker fills the table as a separate pass). Consequence for ordering: **order 1 (the substrate) couples only to declaration symbols** (actor identity for `spawn <Name>`, already in `ck_hir`), so it proceeds independently of the lowering; **order 2 (eval in a behavior) consumes the owned expression tree**, so it rendezvous with `master`'s lowering and cannot start until that lands and merges. `master` owns and *extends* `ck_hir`; the runtime **consumes** it (the behavior evaluator lives in `ck_eval`, already a `ck_hir` dependent) and defines no HIR here — `ck_hir` is shared, not routed around. The floor's own machinery (supervisor / carrier / arena) may live in a new crate, which is orthogonal. Rule 2's "*typed* HIR" guarantee is relaxed until the checker fills the side-table — a dynamic tree-walker can run before then. Named so none of this is invisible debt.

The chain is internal to the runtime too: mocked effects need the dispatch machinery; real effects need the crossing intrinsic; multi-actor concurrency needs the rest of the floor that nothing before it required; the upcall features need a floor to upcall *from*. None can be reordered.

## Status legend

Same as [../slices.md](../slices.md): ✅ landed · ⏳ in progress · ⬜ not started, design locked · 🚫 blocked on an open design item.

## The slice cascade

Slices land in the **Order** below (floor-first). The **Spec** column points at the refinable per-slice file where that slice is grown — those files keep stable `R*` identifiers (and the substrate's own spec); the `R*` labels are detail-file names, never global slice numbers. Global slice numbers (the `slices.md` index) attach **at landing**, continuing from wherever the front-end stages leave off.

| Order | Slice | Spec | What it lands | Gating fixture — the trap that fires | Status |
|---|---|---|---|---|---|
| **1** | Substrate & supervisor | [substrate-and-supervisor.md](substrate-and-supervisor.md) | `ck --interactive` boots the root supervisor on a single carrier + event loop; `spawn <Name>` → supervisor spawns an `Ephemeral` child in its own (safe) arena, runs its behavior to completion, emits lifecycle events, reclaims the arena on stop; minimal `MetaStream` (`ActorSpawned` / `ActorDespawned` / `MessageSent` / `MessageReceived`) + a minimal `RuntimeState` | spawn a do-nothing actor: the stream shows `ActorSpawned` → `ActorDespawned { Normal }`; reclamation (real) checked via `RuntimeState`; a second spawn reuses cleanly | ⬜ |
| **2** | Test actor (eval in a behavior) | [R1-executor-core.md](R1-executor-core.md) · [00-executor.md](00-executor.md) | the child behavior evaluates a `test fn` body: literals, arithmetic / comparison ops + prefix `-`, ambient `Assert::*` (soft + `guard`); test-lifecycle + `AssertEvaluated` events; `trap` reconciliation wired to the harness (logical `&&` / `||` deferred — parser still gates `and` / `or` on E0047) | a failing `Assert::guard` fires `trap<AssertViolation>`; a passing one yields a clean stream | ✅ |
| **3** | Bindings & control flow | [R2-bindings-control-flow.md](R2-bindings-control-flow.md) | `let`, blocks, `if`/`else`, `match`, `while`, `for`, ranges | a `match`/`for` test computes the expected value | ⬜ |
| **4** | Calls & recursion | [R3-calls-recursion.md](R3-calls-recursion.md) | function application, call frames, recursion, lambdas (the `(e: MetaEvent) => …` predicates the harness's `Assert::*` combinators use) | a recursive helper + a lambda predicate evaluate | ⬜ |
| **5** | Unhappy path | [R4-unhappy-path.md](R4-unhappy-path.md) | typed error values, `return`, `catch`, `defer`, error propagation | `trap<UserError>` fires; `defer` runs on the error path | ⬜ |
| **6** | Raise path | [R5-raise-path.md](R5-raise-path.md) | `Panic::raise`, raised payloads, stack unwinding with `defer` (OOM excluded — needs the allocator, order 11) | `trap<_>` fires for a deliberate `Panic::raise` | ⬜ |
| **7** | Mocked effects | [R6-mocked-effects.md](R6-mocked-effects.md) | effect dispatch + provider auto-DI; `test { }` mock blocks wired as **synchronous-local** providers (`state` / `fn` / `seed fn`). No FFI | a test with a mocked effect asserts on the mock; effect-call meta events emit | ⬜ |
| **8** | Native leaf | [R7-native-leaf.md](R7-native-leaf.md) | the crossing intrinsic + native-leaf lowering; first real provider (`Time::now` → `clock_gettime`) | a test against the real `Time` provider; meta event identical in shape to its mock | ⬜ |
| **9** | Lifetimes & supervision | [R9-lifetimes-supervision.md](R9-lifetimes-supervision.md) | `Ephemeral` / `Singleton` / `Bound`, supervisor **restart**, `despawn` — thickens the supervisor that order 1 introduced | a supervised child dies and restarts; the meta stream shows the restart | 🚫 |
| **10** | Multi-actor + as-if optimizer | [R8-the-floor.md](R8-the-floor.md) · [R10-as-if-optimizer.md](R10-as-if-optimizer.md) | the rest of the floor — multi-actor `send` / `receive`, ownership-on-`send` transport between user actors; then the formal as-if contract: reclassify naively-concurrent actors to native-leaf / synchronous-local where provable; multi-carrier / work-stealing | `MessageSent` / `MessageReceived` between two user actors; then the whole prior corpus re-runs under optimization with a **meta-stream diff of zero** | 🚫 |
| **11** | OOM → raise upcall | [R11-oom-panic-upcall.md](R11-oom-panic-upcall.md) | the allocator upcalls a first-class `Panic::raise(OutOfMemory)` on page-map failure instead of aborting (needs the real arena from decision 4's destination) | `trap<OutOfMemory>` fires under a constrained arena | ⬜ |
| **12** | Deterministic replay | [R12-deterministic-replay.md](R12-deterministic-replay.md) | scheduler records its ordering decisions via upcall; replay seed; divergence reports | a recorded concurrent test replays to an identical meta stream | 🚫 |

Each Spec file is that slice's **refinable spec**: its goal, gating fixture, front-end prerequisite, dependency, and open questions, grown before and as the slice lands. This table stays the index; the [phase detail](#phase-detail) below is the cross-slice narrative. The two doc axes are distinct: the Spec files are the per-slice **spec / refinement** surface, while the [per-phase docs](#planned-per-phase-docs) (`00-executor.md` …) are the **landed-mechanics** references, each grouping the slices of one phase and written only once that phase's first slice lands.

Hot-reload (impl doc 09) is a later phase of this same cascade and is not yet sliced.

## Phase detail

### Phase A — the floor substrate (order 1): a live actor system

The priority. Order 1 is the smallest *actor substrate*: `ck --interactive` boots a root supervisor on one carrier with a shared event loop, the supervisor can spawn an `Ephemeral` child into its own arena, run the child's behavior to completion, and reclaim the arena on stop. The first child behavior is trivial (it emits a marker meta event and returns). From here the meta stream records a real actor lifecycle — `ActorSpawned` → `ActorDespawned { Normal }` — and reclamation (real, whole-arena free on stop) is inspected via `RuntimeState`; the no-GC teardown discipline is observable.

**Front-end prerequisite:** `actor`-declaration name resolution only — already landed (the N-layer makes actor names globally unique), so `spawn <Name>` resolves a name to an actor decl; the behavior body it runs starts trivial.

### Phase B — the test actor (order 2): get tests running

Order 2 makes the child's behavior *run a `test fn`*: enough evaluation to run `Assert::check(1 + 1 == 2, "arithmetic holds")`, the test-lifecycle + `AssertEvaluated` events, and the `trap` reconciliation that turns "it ran" into "it passed / failed." This is the old executor-core content, now living **inside an actor's behavior** rather than in a standalone tree-walker. `Assert` is **ambient** ([assert.md](../../assert.md#ambient-and-signature-invisible)) — no effect row, no per-call DI — so the behavior special-cases `Assert::*` to a built-in observation path. From order 2 on, the corpus accumulates.

### Phase C — pure behavior, all failure modes (orders 3–6): widen the runner

Orders 3–6 widen what a behavior can evaluate to cover any *pure* CkLang program and **every failure category except OOM**: control flow (3), calls + recursion (4), the unhappy (typed-error) path (5), the raise (`Panic::raise`) path (6). The assert observation is already covered by order 2; the happy path is the default. This front-loads the [failure-and-observation model](../../principles.md#failure-modes-and-the-observation-axis) before any multi-actor concurrency exists, which is what makes the early corpus trustworthy.

**Front-end prerequisite:** order 3 adds binding/pattern resolution and control-flow result types; order 4 adds function signatures and application; order 5 touches error-row typing (and brushes the [effect graph](../../effects.md)); order 6 needs the catastrophic-condition error types (`OutOfMemory`, `Unreachable`, `HardwareFault`, …). Each is a thin widening, landed in step.

### Phase D — effects (orders 7–8): hermetic then real

Order 7 lands the effect-dispatch + auto-DI mechanism and wires `test { }` mock blocks as synchronous-local providers — effects stay pure CkLang, so the corpus covers effectful logic hermetically. Order 8 introduces the single irreducible foreign capability the cheapest lowering needs — the crossing intrinsic — and the native-leaf lowering on top of it; `Time::now` is the natural first real provider, and its gate is that the real meta event is shape-identical to its order-7 mock.

### Phase E — concurrency & supervision (orders 9–10)

Order 9 thickens the order-1 supervisor into the full lifetime + supervision model (`Ephemeral` / `Singleton` / `Bound`, restart, `despawn`) — the rest of [todo #1](../../../todo.md). Order 10 lands the rest of the floor (multi-actor `send` / `receive` between user actors, the concurrency big-bang of [runtime.md · the native floor](../../runtime.md#the-native-floor)) and then the formal **as-if contract** ([todo #9.1](../../../todo.md)) as an optimizer over the naive `spawn ⇒ concurrent, else synchronous-local` classifier; its acceptance test is the strongest the harness offers — the whole prior corpus re-runs under optimization with a zero-diff meta stream.

### Phase F — upcalls (orders 11–12): failure-mode and replay

Order 11 makes OOM a first-class panic via the allocator upcall ([runtime.md](../../runtime.md#the-floors-two-interfaces)) — the one failure mode Phase C deferred — and needs the real arena (decision 4's destination). Order 12 lands deterministic replay: the scheduler records ordering through an upcall, and a recorded concurrent test replays to an identical stream.

## Planned per-phase docs

Each is written when its first slice lands (per [../README.md](../README.md): impl docs grow with slices, and may not commit to an unresolved design question):

| Doc | Covers | First slice |
|---|---|---|
| `03-the-floor.md` | supervisor, scheduler, carrier, event loop, arena, spawn / reclaim | order 1 |
| `00-executor.md` | behavior eval, failure-and-observation reporting, `trap` reconciliation, `MetaStream` emission | order 2 |
| `01-mock-providers.md` | effect dispatch, auto-DI, synchronous-local mocks | order 7 |
| `02-native-leaf.md` | the crossing intrinsic, native-leaf lowering | order 8 |
| `04-upcalls.md` | OOM→panic, replay recording, supervision restart, meta seeding | order 11 |

## How this integrates with `slices.md`

This directory is the detail doc for the **interpreter / runtime** stage of [../slices.md](../slices.md) — the role `03-parser.md` plays for the parser. When a runtime slice lands: assign it its global number in `slices.md`, move its row to **Done** there, and point the row at the most specific anchor here. The **Order** column is this doc's landing sequence; the `R*` (and substrate) Spec-file names are stable detail-file identifiers; neither is a global slice number.
