# `effect Log` — logging

**Status: Sketched.** Operation contracts are pending the standard-library design pass.

## Role

`Log` is the capability for emitting human-readable log lines. A function that produces log output must declare `effect Log`.

## Operation surface (sketched)

Per [../effects.md](../effects.md#standard-effect-set):

```
effect Log {
  fn info(msg: String)  -> Unit
  fn warn(msg: String)  -> Unit
  fn error(msg: String) -> Unit
  fn debug(msg: String) -> Unit
}
```

The full sketch may include:

- **Structured fields** alongside the message string — `Log::info_with(msg, fields)` where `fields` is a record or `TaggedValue` map.
- **`trace` / `fatal` levels.**
- **Per-call-site filtering** — though the typical answer is "use `Meta` for structured observability, use `Log` for human-readable lines."

Exact surface lands in the stdlib design pass.

## `Log` vs `Meta`

The two are complementary:

- **`Log`** is for *humans* reading text. Free-form messages, log levels, log files.
- **`Meta`** ([effect_meta.md](effect_meta.md)) is for *machines* (and AI) reading structured events. Schema, types, correlation IDs.

A program in development emits both — `Log::info("…")` for the developer tailing the file, `Meta::emit(…)` for the AI subscribing to the substrate. A production system may turn `Log` down (level filtering) without affecting `Meta` emission, or vice versa.

There is intentionally no automatic forwarding from `Log` to `Meta`. They are different channels with different audiences. A `LogLine` `MetaEvent` variant may exist, but writing to `Log` does not implicitly emit a meta event — the program author chooses, per call site, which channel is appropriate.

## `Log` is *not* the canonical telemetry path

For metrics, traces, structured events, and any data the AI consumes for verify-and-adapt — use `Meta`. `Log` is the language's nod to "humans grep log files." Both stay in the stdlib; neither subsumes the other.

## What is locked

- **Existence.** `Log` is in the standard effect set.
- **Role.** Human-readable logging.
- **Operation *names*.** `info`, `warn`, `error`, `debug` at minimum.
- **Project-global uniqueness.** Per [../effects.md](../effects.md#name-uniqueness) — supply-chain security applies here too. A third-party `effect Log` is a compile error. Use a different name (`AuditLog`) or contribute upstream.

## What is pending design

- **Full operation set.** Structured-fields variants, level filtering, formatting.
- **Output sink configuration.** Stdout, file, syslog, journald — exposed via different production providers.
- **Log-level filtering.** Compile-time or runtime?
- **Interaction with the run-mode system.** Does `debug` mode auto-elevate logging? Probably not — modes gate `Meta` emission, not `Log`.

## Production providers

Production providers will likely include `mod StdoutLog provides Log`, `mod FileLog provides Log`, and similar. The `test` block in the effect declaration captures emitted lines in a `List<String>` for inspection in `test fn` (see the pattern in [../effects.md](../effects.md#writing-tests)).

## See also

- [../effects.md](../effects.md) — effect mechanics.
- [effect_meta.md](effect_meta.md) — the structured-events sibling channel.
