# `effect Meta` — observability substrate

**Status: Locked surface** (see [../meta-substrate.md](../meta-substrate.md)). The emission table for `dev` / `debug` / `release` modes is fixed; the `MetaEvent` schema is closed.

`Meta` is the language's [meta-substrate](../meta-substrate.md): the second of the [two-substrate runtime](../principles.md#the-two-substrate-runtime). The program substrate runs your code; the meta substrate emits the structured event stream the AI agent (and any other tool) consumes to understand what the program is doing.

`Meta` is the only effect with a **built-in default provider**: it resolves to `RuntimeMeta` with no configuration. You can route it to a different `provides Meta` module via the environment's config, but you never need to declare anything just to use `Meta`. See [../effects.md](../effects.md#the-meta-effect-and-its-default-provider).

## Why `Meta` exists

Raised panics (`Panic::raise`), every `assert` observation, actor lifecycle events, supervisor decisions, message passing, HTTP request completion, and (in `debug` mode) every function entry/exit and match arm — all of this emits to `Meta`. The AI consumes this stream and self-corrects: a failing assert produces a `Meta::emit(AssertEvaluated { passed: false, … })` event that the AI sees in real time, with the full envelope including hint, stacktrace, and trace correlation.

Without `Meta`, the AI is reduced to log-scraping. With it, the AI has typed, structured, schema-stable access to every interesting moment in the program's execution.

## Contract

The operation surface emits `MetaEvent` values to the substrate. The canonical `MetaEvent` schema, mode-gated emission table, subscription model, and custom-telemetry path live in [../meta-substrate.md](../meta-substrate.md).

A small sketch (full contract in [meta-substrate.md](../meta-substrate.md)):

```
effect Meta {
  fn emit(event: MetaEvent) -> Unit
  // … see meta-substrate.md for the full event-emitting surface and subscription model
}
```

The `MetaEvent` type is a closed sum over a fixed variant set: `PanicRaised`, `AssertEvaluated`, `ActorSpawned` / `Despawned`, `SupervisorDecision`, `EffectCalled` / `EffectReturned`, `MessageSent` / `MessageReceived`, `MailboxDepth`, `FnEntered` / `FnExited`, `CatchInvoked`, `DeferExecuted`, `MatchArmSelected`, `StateMutated`, `AllocationOccurred`, `HttpRequestCompleted`, `TestStarted` / `TestPassed` / `TestFailed`. The list is closed (see [../principles.md#closed-modules](../principles.md#closed-modules)); new variants are language-level additions, not user extensions.

## Built-in default provider — why it is the only one

`Panic::raise` and `assert` desugar into `Meta::emit(…)` plus the control transfer. If `Meta` resolved like every other effect — its provider named in the environment's config — every program would have to configure a `Meta` provider before its asserts and panics could resolve at all. The built-in `RuntimeMeta` default removes that ceremony while keeping override available: point the environment's config at a different `provides Meta` module (e.g. `HoneycombMeta`) and the runtime swaps it in, globally, not per actor.

No other effect has a built-in default. The rule is "every other effect's provider is named in config; `Meta` is the documented carve-out that needs none."

## Mode-gated emission

The schema is fixed; what *actually* emits is gated at each call site by the runtime mode (`release` / `dev` / `debug`). The full table is in [../meta-substrate.md](../meta-substrate.md#mode-based-emission). Summary:

- **`release`** — only the events you cannot afford to lose: panics, assert failures, actor crashes, supervisor decisions, HTTP completions.
- **`dev`** — adds spawn/despawn, effect calls, sampled assert passes and mailbox depth, rate-aggregated message events.
- **`debug`** — emits everything, including function entry/exit, every match arm, every state mutation, every allocation.

The compiler always generates code capable of emitting any event; the runtime checks the mode bit at each site. Disabled paths are ~free.

## Custom telemetry

User code can emit its own events through `Meta::emit_custom(…)` (sketch — exact name pending the stdlib design pass). The payload type is `TaggedValue`, which is the only stdlib type currently **Pending**; see [type_tagged_value.md](type_tagged_value.md) and [../open-questions.md](../open-questions.md#5-taggedvalue-shape).

## Provider

`Meta` is provided by `RuntimeMeta`, the runtime-bundled actor that holds the subscription table, the in-memory event buffer, and the dispatch loop. `RuntimeMeta` is one of the few `actor X provides Effect` providers in the stdlib (most providers are `mod X provides Effect`) — it needs its own state and supervision, so it is an actor. See [../meta-substrate.md](../meta-substrate.md) and [../effects.md](../effects.md#module-providers-vs-actor-providers).

## See also

- [../meta-substrate.md](../meta-substrate.md) — canonical reference: schema, subscription, custom telemetry, mode table.
- [../principles.md#the-two-substrate-runtime](../principles.md#the-two-substrate-runtime) — why this exists.
- [effect_panic.md](effect_panic.md) — `Panic::raise` desugars through `Meta::emit`.
- [type_tagged_value.md](type_tagged_value.md) — payload type for custom events.
- [type_traceid.md](type_traceid.md) — correlation identifier on every event.
