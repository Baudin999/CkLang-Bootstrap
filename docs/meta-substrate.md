# The Meta Substrate

This is the contract for the **meta substrate** — the second of CkLang's two runtime layers (see [principles.md](principles.md#the-two-substrate-runtime)). It defines the `Meta` effect, the closed `MetaEvent` sum type, mode-based emission, and how AI clients subscribe.

The substrate exists to serve **the AI agent writing, reviewing, and self-correcting CkLang code**. Every variant in the schema corresponds to a concrete need in the AI's verify-and-adapt loop. If a variant doesn't pull its weight against that need, it doesn't ship.

## Why these specific events

An AI improving a CkLang program needs six things at runtime:

| Layer | What the AI does | What the substrate must provide |
|---|---|---|
| 1. Observability | See what the program is doing | Function calls, effect ops, message flow, state mutations, failures |
| 2. Causality | Know what caused what | Trace IDs across actor boundaries; `cause` chains on error values; parent-child spawn relationships |
| 3. Comparison to expectation | Match runtime behavior against spec and test | Event fields structurally mirror signature elements (effect names, op names, payload types, predicate text) |
| 4. Hypothesis formation | Given a discrepancy, what code paths explain it | Source location on every event; stacktrace on every failure; "what was happening just before" via correlated events |
| 5. Validation | Did the proposed fix work | Test events (pass/fail); disappearance of previously-emitted events |
| 6. Learning | What patterns predict what bugs | Structured (not log-line) events; consistent schema across categories |

The schema below is designed against this list. Coverage is the bar.

## The `Meta` effect contract

```
effect Meta {
  /// <summary>Emit a structured event into the meta substrate.</summary>
  /// <param name="event">The event to record.</param>
  fn emit(event: MetaEvent) -> Unit

  /// <summary>Register an actor as a subscriber for events of a given kind.</summary>
  /// <param name="subscriber">The actor that will receive matching events as messages.</param>
  /// <param name="kind">Which event variant to subscribe to.</param>
  fn subscribe<T>(subscriber: Actor<T>, kind: EventKind) -> Unit

  /// <summary>Remove a subscription.</summary>
  /// <param name="subscriber">The previously-registered subscriber.</param>
  /// <param name="kind">The kind to stop receiving.</param>
  fn unsubscribe<T>(subscriber: Actor<T>, kind: EventKind) -> Unit

  test {
    state {
      events:      List<MetaEvent>            = [],
      subscribers: Map<EventKind, List<ActorId<_>>> = Map::new(),
    }

    fn emit(event: MetaEvent) -> Unit {
      events.append(event)
    }
    fn subscribe<T>(subscriber: Actor<T>, kind: EventKind) -> Unit {
      subscribers.get_or_init(kind).append(subscriber.id())
    }
    fn unsubscribe<T>(subscriber: Actor<T>, kind: EventKind) -> Unit {
      subscribers.get(kind).remove(subscriber.id())
    }

    // Derived inspection helpers — plain `fn`s, not `seed fn`s: they read
    // state, they don't seed it. The full recording is read directly as
    // `m.events`; these just filter and count it.
    fn events_of(kind: EventKind) -> List<MetaEvent> {
      events.filter((e: MetaEvent) => e.kind() == kind)
    }
    fn subscriber_count(kind: EventKind) -> u32 {
      subscribers.get(kind).length
    }
  }
}
```

`Meta` resolves to a built-in default provider, `RuntimeMeta` (an actor), with no per-actor declaration — see [effects.md](effects.md#the-meta-effect-and-its-default-provider). Route it elsewhere by selecting a different `provides Meta` module in the environment's config.

## Common envelope on every event

Every `MetaEvent` variant carries a common header, plus variant-specific payload:

| Field | Type | Set by | Purpose |
|---|---|---|---|
| `trace_id` | `TraceId` | runtime | Correlation ID; propagates across `send` boundaries |
| `actor` | `ActorId<_>` | runtime | Which actor produced this event |
| `site` | `SourceLoc` | compiler | File:line:col of the source position |
| `wallclock` | `Instant` | runtime | Real-world timestamp at emission |
| `mode_emitted` | `Mode` | runtime | Which mode (`release`/`dev`/`debug`) caused this event to emit |

The header is structurally the same for every variant. The AI can correlate any two events by `trace_id`, navigate from any event to the source via `site`, and order by `wallclock`.

## The closed `MetaEvent` sum type

`MetaEvent` is **closed** per the [Closed Modules](principles.md#closed-modules) principle. Built-in variants only; user-defined custom telemetry uses a parallel user-declared effect (see "Custom telemetry" below).

```
data MetaEvent {
  // ── Failures & observations ───────────────────────────────────────────────
  PanicRaised      { err: Error },
  AssertEvaluated  { predicate: String, passed: Bool, kind: AssertKind, operands: List<TaggedValue>, narrowed: List<TypeNarrowing> },

  // ── Control flow ────────────────────────────────────────────────────────
  FnEntered        { fn_name: String, args: List<TaggedValue> },
  FnExited         { fn_name: String, returned: TaggedValue, elapsed: Duration },
  CatchInvoked     { handler_site: SourceLoc, caught: Error },
  DeferExecuted    { defer_site: SourceLoc, raised: Error or NoErr },
  MatchArmSelected { arm_site: SourceLoc, arm_index: u32 },

  // ── Actor lifecycle ─────────────────────────────────────────────────────
  ActorSpawned        { kind: String, args: List<TaggedValue>, parent: ActorId<_> or NoParent },
  ActorDespawned      { reason: DespawnReason },
  ActorCrashed        { err: Error, will_restart: Bool },
  SupervisorDecision  { policy: String, decision: SupervisorAction },

  // ── Effects ─────────────────────────────────────────────────────────────
  EffectCalled    { effect_name: String, op: String, args: List<TaggedValue> },
  EffectReturned  { effect_name: String, op: String, returned: TaggedValue, elapsed: Duration },

  // ── Messaging ───────────────────────────────────────────────────────────
  MessageSent     { from: ActorId<_>, to: ActorId<_>, type_name: String },
  MessageReceived { by: ActorId<_>, type_name: String, queue_time: Duration },
  MailboxDepth    { actor: ActorId<_>, type_name: String, depth: u32 },

  // ── State ───────────────────────────────────────────────────────────────
  StateMutated { actor: ActorId<_>, field: String, from: TaggedValue, to: TaggedValue },

  // ── Memory / arenas ──────────────────────────────────────────────────────
  ArenaHighWater { actor: ActorId<_>, bytes: u64 },
  ArenaReclaimed { actor: ActorId<_> },

  // ── Performance ─────────────────────────────────────────────────────────
  AllocationOccurred    { size: u64, context: String },
  HttpRequestCompleted  { actor: ActorId<_>, method: String, path: String, status: u32, latency: Duration },

  // ── Tests ───────────────────────────────────────────────────────────────
  TestStarted { test_name: String, rnd_seed: u64 },
  TestPassed  { test_name: String, elapsed: Duration },
  TestFailed  { test_name: String, failed_asserts: List<AssertEvaluated>, elapsed: Duration },
}
```

> **`AssertEvaluated` and `TestFailed` reflect the assert model** (see [assert.md](assert.md) and [decisions-assert-model.md §10](decisions/decisions-assert-model.md)): every assert — soft or `Assert::guard` — emits an `AssertEvaluated`; the `kind` field marks which, the `operands` carry comparator values for a field-level diff, and `narrowed` is populated only for a `guard`. Because soft asserts are *collect-all* (non-fatal), a test fails with **the list** of failed observations, not a single payload — hence `TestFailed.failed_asserts`. A fatal `guard` failure additionally surfaces as the raised [`AssertViolation`](stdlib/type_err.md#assertviolation), observable via `PanicRaised` / `CatchInvoked` / `ActorCrashed` like any raise. **OPEN — the exact field shapes** of `AssertEvaluated` and `TestFailed` are still being finalized; the intent above is locked.
>
> **Bootstrap status (v0, slice P2.1, 2026-07-01):** the Rust floor emits the
> **soft** subset from the compiled `ckc test` path — `AssertEvaluated { actor,
> kind: Soft, predicate, passed, hint, site }`, `TestStarted`, `TestPassed`, and
> `TestFailed { actor, test_name, failed: List<FailedAssert> }`. A failing soft
> assert is non-fatal (the test runs to completion). The `operands` /`narrowed`
> fields and `Assert::guard` (fatal) are not emitted yet — those land with the
> assert-data widening and the raise slice.

## What each variant gives the AI

| Variant | What the AI does with it |
|---|---|
| `PanicRaised` | The full raised error value (payload, hint, cause, stacktrace, site) is the AI's primary failure-investigation record. A raise is by definition *unaccounted-for*, so a `PanicRaised` event flags a path that most likely should have been a returned, matched error — exactly the "drive raises to zero" signal (see [errors.md](errors.md#great-design-drive-raises-to-zero)). |
| `AssertEvaluated` | Every assert — soft or `guard` — emits one (pass and fail). Passing asserts confirm invariants; failing ones mark *data-not-code* defects (see [assert.md](assert.md)). `kind` distinguishes soft (collect-all, continues) from `guard` (fatal); `operands` give comparators a field-level diff; `narrowed` (guard only) tells the AI what types tightened — useful for spec inference. Under stress, many soft firings are *informative*; `guard` failures are *defects*. |
| `FnEntered` / `FnExited` | Reconstruct call chains; measure timing distributions; detect functions whose signatures don't match observed behavior (e.g., a fn declared `-> Int` returning negative when the AI expected non-negative). |
| `CatchInvoked` | Distinguishes "error happened" from "error was handled." A `CatchInvoked` after a `PanicRaised` with matching trace_id closes the loop; an uncaught panic surfaces as `ActorCrashed`. |
| `DeferExecuted` | Verifies cleanup actually ran (linear-cleanup property). The `raised` field surfaces defer-internal failures. |
| `MatchArmSelected` | Coverage data: which arms fire, which never do (proposed dead-code removal). |
| `ActorSpawned` / `ActorDespawned` / `ActorCrashed` | Reconstruct the actor tree's evolution; identify hot crash sites; correlate child crashes to parent supervisor policy. |
| `SupervisorDecision` | The supervisor's behavior is now observable, not opaque — the AI sees restart counts, escalations, kills. |
| `EffectCalled` / `EffectReturned` | Side-effect activity; per-op latency; sequence of effect calls within a function (compare to spec's effect row). |
| `MessageSent` / `MessageReceived` / `MailboxDepth` | Inter-actor flow; detect backpressure (depth growing), starvation (no receives), and message types never consumed (potential bug). |
| `StateMutated` | Causal debugging — "what changed just before the bug?" Pairs with trace_id for time-travel-style queries. |
| `ArenaHighWater` / `ArenaReclaimed` | The per-actor [arena](impl/memory-model/arenas.md) leak/pressure signal: `ArenaHighWater.bytes` is the peak an actor's arena reached over its life (the leak signal), and `ArenaReclaimed` confirms the arena was freed wholesale on death — together they prove *no leak across a spawn/death cycle*. Emitted at despawn from a real measured high-water, never a hardcoded value. |
| `AllocationOccurred` | Memory-pressure detection; allocator-context auditing (the `context` is the `Alloc<Ctx>` parameter). |
| `HttpRequestCompleted` | User-facing performance and error rates by route. |
| `TestStarted` / `TestPassed` / `TestFailed` | The verification side of the [context triangle](principles.md#the-context-triangle-header-test-meta). The AI runs tests after proposing a fix; the events confirm or refute the patch. |

## The `EventKind` enum and `data` helpers

`EventKind` is parallel to `MetaEvent`'s variants — one kind per variant, used for `subscribe`/`unsubscribe`:

```
data EventKind {
  PanicRaised, AssertEvaluated,
  FnEntered, FnExited, CatchInvoked, DeferExecuted, MatchArmSelected,
  ActorSpawned, ActorDespawned, ActorCrashed, SupervisorDecision,
  EffectCalled, EffectReturned,
  MessageSent, MessageReceived, MailboxDepth,
  StateMutated,
  AllocationOccurred, HttpRequestCompleted,
  TestStarted, TestPassed, TestFailed,
}

data DespawnReason       { Normal, Stopped, Crashed(Error), SupervisorKilled, ProgramExit }
data SupervisorAction    { Restart, NoRestart, Escalate, Kill }
data NoParent            { }
data NoErr               { }
data TypeNarrowing       { variable: String, from_type: String, to_type: String }
data AssertKind          { Soft, Guard }
```

`Error` above is the built-in [`Error` trait](stdlib/type_err.md#the-error-trait) used as a *type* — "some value implementing `Error`." An error is just data — there is no `Err<T>` wrapper type (see [types.md](types.md#errors-are-data)); the rich `hint` / `site` / `stacktrace` / `cause` fields the trait contributes live on the value itself. Because a meta payload carries whatever concrete error was raised, this is an *existential* use of `Error`: a subscriber recovers the concrete error by matching on its type (which then exposes that type's own fields, `payload` included if it has one). Only the runtime representation of an erased `Error` is still an implementation choice — see [stdlib/type_err.md](stdlib/type_err.md#the-error-trait).

`TaggedValue` is the runtime-tagged-value type defined by the stdlib (a closed sum type over the language's primitives plus user-defined records and variants — its exact shape lives in [types.md](types.md) once finalized).

## Mode-based emission

The schema is fixed; what *actually* emits is gated at each emission site by the runtime mode (see [principles.md](principles.md#run-modes)):

| Variant | `release` | `dev` | `debug` |
|---|---|---|---|
| `PanicRaised` | ✓ | ✓ | ✓ |
| `AssertEvaluated` (pass) | provider | sampled | ✓ |
| `AssertEvaluated` (fail) | provider | ✓ | ✓ |
| `ActorCrashed` | ✓ | ✓ | ✓ |
| `SupervisorDecision` | ✓ | ✓ | ✓ |
| `ActorSpawned` / `Despawned` | — | ✓ | ✓ |
| `EffectCalled` / `EffectReturned` | — | ✓ | ✓ |
| `MessageSent` / `MessageReceived` | — | rates only | ✓ each |
| `MailboxDepth` | — | sampled | ✓ |
| `HttpRequestCompleted` | ✓ | ✓ | ✓ |
| `FnEntered` / `FnExited` | — | — | ✓ |
| `CatchInvoked` / `DeferExecuted` | — | — | ✓ |
| `MatchArmSelected` | — | — | ✓ |
| `StateMutated` | — | — | ✓ |
| `AllocationOccurred` | — | — | ✓ |
| `TestStarted` / `Passed` / `Failed` | n/a | n/a | ✓ (test runs only) |

The compiler always generates code capable of emitting any event; the runtime checks the mode bit at each emission site. Disabled paths are branch-predicted and ~free.

**`AssertEvaluated` is the exception — it is provider-gated, not mode-gated.** Asserts are no longer "stripped in release"; their lifetime is a [provider choice](assert.md#the-provider-seam-test-vs-production). The default production provider is **OTEL**, so `AssertEvaluated` stays **live** in release (`guard` validating untrusted data is load-bearing for correctness and must not vanish) — hence `provider` rather than `—` in the release column. A no-op provider reproduces the old "free in release" behavior. In dev/test/debug the test/meta provider does the heavy lifting and the AI's verify-and-adapt loop reads every firing.

## Subscribing — AI clients as actors

An AI client subscribing to the substrate is just an actor that registers for the kinds it cares about during `spawn`. The `Meta` effect is always available — it has a built-in default provider (see [effects.md](effects.md#the-meta-effect-and-its-default-provider)) — and, like `Alloc<Ctx>`, is **never written in the effect row**. Calls to `Meta::*` always resolve; the compiler tracks the implicit dependency without requiring a declaration.

```
actor AiInvestigator {
  state { backlog: List<MetaEvent> = [] }

  spawn() -> Unit {
    Meta::subscribe(self, EventKind::PanicRaised)
    Meta::subscribe(self, EventKind::AssertEvaluated)
    Meta::subscribe(self, EventKind::ActorCrashed)
    Meta::subscribe(self, EventKind::TestFailed)
  }

  receive<MetaEvent>(event) effect Net {
    backlog.append(event)
    if should_investigate(event) {
      submit_to_backend(event)
    }
  }

  fn should_investigate(e: MetaEvent) -> Bool { … }
  fn submit_to_backend(e: MetaEvent) -> Unit effect Net { … }

  test { … }
}
```

Multiple subscribers per kind are allowed; the meta-supervisor fans events out to every registered subscriber. Standard actor mailbox semantics apply — backpressure if a subscriber is slow, with telemetry on dropped events emitted *by the meta-supervisor itself* (turtles).

## The control channel — commands in

The substrate so far is emit-only: events flow out, subscribers consume. The bundled editor (and any other authorized client) also needs to *act* on the runtime — send a message to an actor, call an endpoint, trigger a hot reload, start a replay recording. These flow over a **control channel** added to the `Meta` effect.

The control channel makes the substrate bidirectional. Same channel, both directions. The editor, AI clients, and dashboards all use it; there is no editor-specific protocol. See [editor.md](editor.md#communication-with-inspected-programs) for the full editor-side view.

```
effect Meta {
  // ... emit, subscribe, unsubscribe as above ...

  /// <summary>Send a typed message to a running actor's mailbox.</summary>
  /// <raises name="MailboxClosed">If the target actor has been despawned.</raises>
  fn send_to<T>(target: ActorId<T>, message: T) -> Unit or MailboxClosed

  /// <summary>Invoke an actor's `http` slot synchronously.</summary>
  /// <raises name="NoRoute">If no actor's `const path` matches.</raises>
  fn call_endpoint(request: HttpRequest) -> HttpResponse or NoRoute

  /// <summary>Change an actor's supervision policy at runtime. Applies on next failure.</summary>
  fn change_supervision(target: ActorId<_>, policy: SupervisionPolicy) -> Unit

  /// <summary>Hot-reload a module the compiler has just rebuilt.</summary>
  fn reload_module(module: ModulePath) -> ReloadResult

  /// <summary>Begin deterministic-replay recording with a filter.</summary>
  fn start_recording(filter: RecordingFilter) -> RecordingId

  /// <summary>Close a recording. Returns the captured trace.</summary>
  fn stop_recording(id: RecordingId) -> Trace

  /// <summary>Replay a recording against an alternate provider set; returns divergence report.</summary>
  fn replay(id: RecordingId, providers: ProviderOverrides) -> ReplayResult
}
```

**Authorization is provider-side.** The default `RuntimeMeta` provider grants the control channel to clients connected over the local Unix socket (filesystem permissions are the auth boundary). TCP-connected clients require explicit auth — the runtime refuses to bind TCP unless the operator opts in with a flag, and the auth scheme is deferred to the remote-inspection design.

**Control commands are observable.** Every command issued and its result emit corresponding `MetaEvent` entries so other subscribers see what happened — the AI watches the editor, the editor watches the AI. The exact `MetaEvent` variant shapes for control-channel observation are deferred to the same schema-evolution decision that gates other additions to the closed `MetaEvent` set; until then, observation goes through the standard `EffectCalled` / `EffectReturned` events on the `Meta` effect itself, since the commands *are* effect operations.

## Custom telemetry — declare your own effect

`MetaEvent` is closed. To emit application-specific events, declare a parallel effect:

```
effect OrderTelemetry {
  /// <summary>Record a completed checkout.</summary>
  fn checkout_completed(order_id: u64, total_cents: u64, items: u32) -> Unit
  /// <summary>Record an abandoned cart.</summary>
  fn cart_abandoned(cart_id: u64, last_step: String) -> Unit

  test { … }
}
```

A provider routes the events wherever they should go — into `Meta::emit` for the AI to see, into an analytics pipeline, into a database, into stdout. The AI sees these events too (if the provider forwards to `Meta::emit` with a wrapping `MetaEvent` variant — there isn't one for arbitrary user telemetry by design, so the right pattern is to keep custom telemetry in its own substrate and let AI clients subscribe to the user-defined effect directly via its own provider).

This is the [closed-modules](principles.md#closed-modules) principle in concrete form: cannot extend `MetaEvent`; can declare a parallel structure; AI clients can observe both.

## Testing the substrate

The `effect Meta` declaration above includes a bundled `test { }` block. Any `test fn` that takes `m: Meta` as a parameter gets a fresh in-memory meta-supervisor:

```
test fn order_emits_checkout(o: OrderTelemetry, m: Meta) {
  process_order(Order { id: 42, total: 1999, items: 3 })

  Assert::equal(o.last_checkout.order_id, 42, "checkout recorded order 42")
  Assert::check(m.events_of(EventKind::EffectCalled).length > 0, "at least one effect call emitted")
}
```

The mock records every emit. Inspection reads state directly — `m.events` is the full recording — and the `events_of(kind)` / `subscriber_count(kind)` `fn` helpers filter and count it. State is fresh per test invocation.

## What's not in v1

Deferred to v2:

- **Wire format** for serialized events (OTLP, JSONL, Protobuf, custom). v1 commits to the schema; consumers serialize at the substrate boundary.
- **AI-client integration protocols.** v1 ships the substrate; the protocols by which an AI agent connects (gRPC? HTTP+SSE? local socket?) are layered on top.
- **Live patching hints.** Events that signal "the AI should consider patching this code path" — out of scope until the AI loop is more mature.
- **Per-actor mode override.** v1 has one mode for the whole program.
- **Mid-flight mode switching.** v1 mode is set at process start.
- **Event schema evolution.** New variants are additive in spirit (the closed-modules principle still applies — extensions come upstream). Versioning policy deferred until the schema sees real use.
- **Backpressure policies** beyond standard bounded mailboxes (priority queues, sampling on overflow, etc.).
- **Persistent event storage.** Events are in-memory and transient in v1; consumers persist on their side if they need history.

The schema is the commitment. The infrastructure around it can iterate.
