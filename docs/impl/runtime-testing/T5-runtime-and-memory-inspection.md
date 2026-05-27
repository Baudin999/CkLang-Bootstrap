# T5 — Runtime & memory inspection

| | |
|---|---|
| **Phase** | The floor — testing the code and the runtime together |
| **Status** | 🚫 blocked (floor gated on actor kinds, todo #1; memory events are proposed schema additions) |
| **Depends on** | [T4](T4-mocked-effect-inspection.md) (effects) + [T1](T1-tests-eval-and-trap-core.md) (the evaluator) |
| **Co-lands with** | [R8 — the floor](../runtime/R8-the-floor.md) + [M1 — arena substrate](../memory-model/M1-arena-substrate.md); the memory-event surface with [M7](../memory-model/M7-determinism-observability.md) |
| **Runtime/memory prerequisite** | the floor (actors, mailboxes, scheduler) and the arena substrate; the proposed memory events added to the closed `MetaEvent` set |
| **Global slice #** | assigned at landing |

The slice the directory is built toward: a test asserts not only **what the code computed** but **what the runtime did underneath**. See [runtime-inspection.md](runtime-inspection.md) for the full surface; this slice lands it.

## Goal

Once the floor ([R8](../runtime/R8-the-floor.md)) and the arena substrate ([M1](../memory-model/M1-arena-substrate.md)) exist, the [`MetaStream`](runtime-inspection.md) carries runtime and memory events, and a `test fn` asserts over them:

- **Actor lifecycle** — `ActorSpawned` / `ActorDespawned` (with `reason`). These events are already in the [closed schema](../../meta-substrate.md#the-closed-metaevent-sum-type), so the lifecycle half is available the moment R8 emits them.
- **Memory reclaimed on stop** — the user's question, *"does the memory get cleaned up when the test actor stops?"*: assert an `ArenaReclaimed` fires for the actor's arena when it dies. The [behavior](../memory-model/arenas.md) is real at M1+R8 (whole-arena free on actor death, [no GC](../../principles.md)); the **assertion** needs `ArenaReclaimed` in the schema — a [proposed event](../memory-model/determinism-and-observability.md#allocation-observability).
- **Leak detection** — assert `ArenaHighWater` stays flat across messages; a climbing high-water is a leak made visible.
- **Buffer discipline** — assert exactly one `BufferFrozen` for an arena (a missed `freeze`, or a double-build, becomes a failed count).
- **Message flow** — `MessageSent` / `MessageReceived` (correlated by `trace_id`), `MailboxDepth` for backpressure.
- **The runner observes its own teardown** — the per-invocation isolation teardown is itself an actor-stop that emits `ArenaReclaimed`, so [isolation is readable, not merely trusted](runtime-inspection.md#the-runner-observes-its-own-teardown).

## Gating fixture

A `# tests` block where a test spawns a child actor, lets it stop, and the stream shows its arena `ArenaReclaimed` — `Assert::any(meta.events, (e: MetaEvent) => e is ArenaReclaimed { arena: child_arena, .. }, "child memory reclaimed on stop")`; plus a leak fixture whose handler retains across messages, caught by an assertion that `ArenaHighWater` is flat (the assertion fails on the leaking version, passes once fixed).

## Scope

- **In:** lifecycle / message / memory assertions off the stream; the runner's self-teardown observability; the `route` corpus app (multi-actor) becoming testable.
- **Out:** deterministic replay and the meta-stream-diff check ([T8](T8-determinism-replay.md)); the as-if optimizer's zero-diff acceptance ([R10](../runtime/R10-as-if-optimizer.md)).

## Blocked on

Two distinct gates, both honored — [no shortcuts](README.md#built-test-runner-first--and-the-runner-already-half-exists):

1. **The floor.** R8 is [blocked on the `spawn` surface](../runtime/R8-the-floor.md) (todo #1, actor kinds). The lifecycle and message events cannot emit until actors exist.
2. **The memory-event schema.** `ArenaReclaimed`, `ArenaHighWater`, `BufferFrozen`, `MessageAllocated` are **proposed**, not in the closed `MetaEvent` set. Adding them is a [meta-substrate.md design change, not a unilateral addition](../memory-model/determinism-and-observability.md#open-questions), co-landing with [M7](../memory-model/M7-determinism-observability.md). Until that lands, this slice can assert the *lifecycle* (`ActorDespawned`) but not the *reclamation* (`ArenaReclaimed`) — the two arrive together with M7.

## Open questions / to refine

- **Granularity of the memory assertion.** Per-allocation events are too noisy; the [likely shape](../memory-model/determinism-and-observability.md#open-questions) is per-message aggregates (`MessageAllocated`, `ArenaHighWater`) plus point events (`BufferFrozen`, `ArenaReclaimed`). The test surface should assert on the aggregates, not raw allocations.
- **Handle identity in assertions.** Matching `ArenaReclaimed { arena: … }` needs a stable arena identity the test can name; the [`(arena-id, offset)` handle representation](../memory-model/determinism-and-observability.md#open-questions) is itself open.
- **Mode.** These events are `debug`-gated ([meta-substrate.md](../../meta-substrate.md#mode-based-emission)); the runner runs tests in a mode where they emit ([runtime-inspection.md](runtime-inspection.md#mode-gating--why-tests-see-everything)).
