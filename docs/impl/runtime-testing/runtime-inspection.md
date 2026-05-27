# Runtime inspection — testing the code and the runtime together

This is the doc the whole directory exists for. A test that only checks return values and mock state tests *the code*. CkLang tests also check *the runtime* — and the two are one subject. "Did `greet` produce the right string" and "did the test actor's memory get cleaned up when it stopped" are the same test asking the system to account for itself.

> **Testing is not only about code execution; it is also about inspection.** The runner's job is not finished when a `test fn` returns the expected value. It is finished when the test has also confirmed the runtime did the right thing underneath: the actor spawned and stopped, its arena was reclaimed, no high-water mark crept upward, the buffer froze once, the message crossed the mailbox. **Testing is the code and the runtime together.**

The inspection surface is the [`MetaStream`](../../meta-substrate.md) — the totally-ordered sequence of structured events the executor and allocator emit while a `test fn` runs. A test asks for it by parameter (`meta: MetaStream`, see [auto-di.md](auto-di.md)) and asserts over `meta.events`.

## Two observation classes, one stream

The stream carries both halves of the system:

| Class | Producer | Example events | Lands |
|---|---|---|---|
| **Program substrate** — what the code did | the [executor](../runtime/README.md) | `FnEntered`/`FnExited`, `AssertEvaluated`, `MatchArmSelected`, `EffectCalled`/`EffectReturned`, `CatchInvoked`, `DeferExecuted` | R1–R7 |
| **Runtime & memory** — what the engine did underneath | the [floor](../runtime/R8-the-floor.md) + the [allocator](../memory-model/README.md) | `ActorSpawned`/`Despawned`/`Crashed`, `SupervisorDecision`, `MessageSent`/`Received`, `MailboxDepth`, `ArenaReclaimed`, `ArenaHighWater`, `BufferFrozen`, `MessageAllocated` | R8+ / M1–M7 |

The first class lets a test reconstruct *behavior*; the second lets it assert *runtime invariants*. Both come off the one stream, which is why the runner co-evolves with the executor **and** the allocator, not just the executor.

## What a test can ask the runtime

Each runtime invariant is a question a `test fn` asks by matching events on `meta`. The events in the **current** closed [`MetaEvent`](../../meta-substrate.md#the-closed-metaevent-sum-type) set are available as soon as their producing slice lands; the memory events are **proposed** (see below).

| Question the test asks | Asserts on | Available |
|---|---|---|
| Did the actor start and stop as expected? | `ActorSpawned` / `ActorDespawned` (`reason`) | [R8](../runtime/R8-the-floor.md) — events already in the schema |
| **Did the memory get cleaned up when the actor stopped?** | `ArenaReclaimed` for that actor's arena | **proposed** — see below |
| Is there a leak? | `ArenaHighWater` stays flat across messages | **proposed** |
| Was the buffer built and frozen exactly once? | exactly one `BufferFrozen` for that arena | **proposed** |
| Is this message handler allocating per-message churn? | `MessageAllocated` flat vs. climbing with input | **proposed** |
| Did the message actually cross? | `MessageSent` / `MessageReceived` with matching `trace_id` | [R8](../runtime/R8-the-floor.md) |
| Is the mailbox backing up? | `MailboxDepth` | [R8](../runtime/R8-the-floor.md) |
| Did cleanup run on the error path? | `DeferExecuted` (`raised` field) | [R5](../runtime/R5-exception-path.md) |
| Did the supervisor restart the crashed child? | `ActorCrashed` (`will_restart`) + `SupervisorDecision` | [R9](../runtime/R9-lifetimes-supervision.md) |

The first column is the user-facing payoff. Memory bugs that are invisible in other languages — a leak, allocation churn, a missed `freeze` — become **assertions on the stream** here, because [no other language has the meta substrate as a first-class, always-present channel](../memory-model/determinism-and-observability.md#allocation-observability) rather than an opt-in profiler.

### The user's question, precisely: reclamation on stop

"Does the memory get cleaned up when the test actor stops?" has two parts the runner must not conflate:

1. **The behavior.** When an actor dies, its whole arena is freed in one shot — there is no per-object GC ([arenas.md](../memory-model/arenas.md), [no-gc](../../principles.md)). This behavior lands with the arena substrate ([M1](../memory-model/M1-arena-substrate.md)) and the floor ([R8](../runtime/R8-the-floor.md)).
2. **The observation.** That free is *testable* only once it emits an `ArenaReclaimed` event the test can match. That event is **proposed**, not yet in the closed `MetaEvent` set ([determinism-and-observability.md](../memory-model/determinism-and-observability.md#allocation-observability)).

So the honest path — and the [no-shortcuts rule](README.md#built-test-runner-first--and-the-runner-already-half-exists) — is: the reclamation behavior is real at M1+R8, but the **assertion** `Assert::any(meta.events, (e: MetaEvent) => e is ArenaReclaimed { arena: childArena, .. }, "child memory reclaimed on stop")` only compiles once `ArenaReclaimed` is added to the schema. That addition is a [meta-substrate.md design change, not a unilateral one](../memory-model/determinism-and-observability.md#open-questions), and it co-lands with [M7](../memory-model/M7-determinism-observability.md). Until then, [T5](T5-runtime-and-memory-inspection.md) can assert the *lifecycle* (`ActorDespawned`) but not the *reclamation*; the two land in lockstep with the memory events.

This is the discipline the directory commits to: the runner asserts on exactly the runtime facts the schema and the engine can already produce, and the memory-inspection assertions arrive precisely when M7 adds their events — no faked stream, no stubbed arena.

## The runner observes its own teardown

The runner guarantees test isolation: [each `test fn` gets fresh mock and actor state](../../effects.md#mocks-as-parameters). Mechanically the runner spins up the test actor, runs the body, then tears it down before the next invocation. That teardown **is** an actor-stop, so it emits the same `ActorDespawned` + (proposed) `ArenaReclaimed` any other actor death does.

This is the meta-substrate's [turtles-all-the-way-down](../../meta-substrate.md#subscribing--ai-clients-as-actors) property applied to the harness: the runner's own isolation guarantee is **observable on the stream it produces**. A test — or a meta-test of the runner itself — can assert that the previous test's arena was reclaimed before this one began, which is the strongest possible statement of "tests don't leak into each other." The runner does not have to *trust* its isolation; it can *read* it.

## Determinism as a testable property

The deepest runtime invariant is that a run is **reproducible**. [Deterministic allocation](../memory-model/determinism-and-observability.md#deterministic-allocation) makes an actor's arena byte-identical across two runs that allocate in the same order, and [R12](../runtime/R12-deterministic-replay.md) records cross-actor scheduling so a concurrent run replays exactly. The test-side payoff: **a recorded test replays to a byte-identical meta stream**, and the runner asserts a meta-stream diff of zero.

This is [T8](T8-determinism-replay.md), the strongest check the harness offers and the acceptance test for the [as-if optimizer](../runtime/R10-as-if-optimizer.md): the whole prior corpus re-runs under optimization and the stream does not change. Determinism is not a property a test *sets up* — it is a property the runner *observes* by diffing two streams, which is only possible because the stream is the inspection surface in the first place.

## Mode gating — why tests see everything

Most runtime and memory events are gated to **`debug` mode** ([meta-substrate.md · mode-based emission](../../meta-substrate.md#mode-based-emission)): `FnEntered`/`Exited`, `StateMutated`, `AllocationOccurred`, `MatchArmSelected`, and `TestStarted`/`Passed`/`Failed` (the last marked *"debug (test runs only)"*). The runner therefore evaluates `test fn`s in a mode where these all emit — otherwise the inspection surface would be empty in release and tests could not see the runtime at all. Production gating (the same events stripped or sampled in release) is a separate provider/mode choice and does not affect the test run. The compiler always *generates* emission-capable code; the runner sets the mode bit so the test sees the full picture.

`AssertEvaluated` is the exception — it is [provider-gated, not mode-gated](../../meta-substrate.md#mode-based-emission); the test/meta provider the runner installs makes every assert firing visible, which is what the [harvester](trap-and-observe.md#harvesting-soft-asserts) reads.
