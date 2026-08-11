# `effect Log` — logging

**Status: Locked** (2026-05-26). The level set, the operation contract, the
`LogLevel`/`LogLine` types, the test-mock shape, the standard provider set, and
the filtering model are settled here. What remains open is *provider* tuning
(a custom sink's own value injection), which is the cross-cutting gap tracked
in [../configuration.md](../configuration.md#what-is-pending-design).

## Role

`Log` is the capability for emitting **human-readable** log lines. A function
that produces log output must declare `effect Log`. It is the human channel;
[`Meta`](effect_meta.md) is the machine channel (see [`Log` vs `Meta`](#log-vs-meta)).

## Contract

```
/// Severity, ordered low -> high. The total order trace < debug < info <
/// warn < error < fatal is what `LOG_LEVEL` filtering compares against.
data LogLevel composes Equals {
  Trace,
  Debug,
  Info,
  Warn,
  Error,
  Fatal,
}

/// One captured log line: its severity and its message. This is what the
/// test mock records; production sinks render it to text.
record LogLine composes Equals {
  level:   LogLevel,
  message: String,
}

effect Log {
  /// <summary>Emit a line at the given level. `msg` is non-empty by the `String` rule.</summary>
  fn trace(msg: String) -> Unit
  fn debug(msg: String) -> Unit
  fn info(msg: String)  -> Unit
  fn warn(msg: String)  -> Unit
  fn error(msg: String) -> Unit
  fn fatal(msg: String) -> Unit

  test { ... see "The test mock" below ... }
}
```

Six levels, one parameter each. `msg` is `String` (structurally non-empty — see
[type_strings.md](type_strings.md)), so `Log::info("")` is a compile error: a
log line with no text is never useful. Operations are rowless — the capability
*is* the effect ([../effects.md](../effects.md#effects-that-compose--encapsulation));
the sink lives in the provider.

### Why six levels — and what `fatal` does *not* mean

`trace` and `fatal` extend the locked-minimum `debug`/`info`/`warn`/`error`
([../effects.md](../effects.md#standard-effect-set)) to the conventional six, so
code ported from other logging libraries lands on familiar names. Two of those
names sit next to other language mechanisms, and the boundaries are explicit:

- **`trace` is still human text**, the finest-grained line below `debug`. It is
  *not* a replacement for [`Meta`](effect_meta.md) structured tracing or
  `debug`-mode event emission. If you want machine-correlated spans, that is
  `Meta`; `trace` is for a developer tailing a file.
- **`fatal` is a log level, not a failure.** `Log::fatal(...)` writes the
  highest-severity line and **returns `Unit` normally** — it does not crash,
  exit, unwind, or transfer control. Crashing is exclusively
  [`Panic::raise`](effect_panic.md) and `assert`; ending the process is
  [`Proc::exit`](effect_proc.md). `fatal` exists for the human-readable line a
  program emits *right before* it raises or the supervisor kills the actor — the
  text companion to the structured `PanicRaised` meta event. Keeping `fatal`
  inert preserves the [failure-and-observation](../principles.md#failure-modes-and-the-observation-axis)
  rule that one mechanism (`Panic`) owns failure: logging never doubles as
  control flow.

## The test mock

Every effect ships a mandatory in-memory `test` block
([../effects.md](../effects.md#the-test-block)). `Log`'s mock records every line
— level and message — into one ordered list:

```
test {
  state {
    entries: List<LogLine> = [],
  }

  fn trace(msg: String) -> Unit { entries.append(LogLine { level: LogLevel::Trace, message: msg }) }
  fn debug(msg: String) -> Unit { entries.append(LogLine { level: LogLevel::Debug, message: msg }) }
  fn info(msg: String)  -> Unit { entries.append(LogLine { level: LogLevel::Info,  message: msg }) }
  fn warn(msg: String)  -> Unit { entries.append(LogLine { level: LogLevel::Warn,  message: msg }) }
  fn error(msg: String) -> Unit { entries.append(LogLine { level: LogLevel::Error, message: msg }) }
  fn fatal(msg: String) -> Unit { entries.append(LogLine { level: LogLevel::Fatal, message: msg }) }

  seed fn clear() -> Unit { entries.clear() }
}
```

A test names `(l: Log)` to get a fresh mock and reads `l.entries` directly —
inspection is a plain state read, never a getter
([../effects.md](../effects.md#mocks-as-parameters)):

```
fn say_hello(name: String) -> Unit effect Log {
  Log::info("Hi, " + name)
}

test fn say_hello(l: Log) {
  say_hello("Vincent")
  Assert::equal(l.entries[0].message, "Hi, Vincent", "logged the greeting")
  Assert::equal(l.entries[0].level, LogLevel::Info, "logged at Info level")
}
```

Recording the level (not just the message) is what lets a test assert *which*
severity a path logged at — "the error branch logged at `Error`" is a direct
`l.entries[0].level` check, no `Meta` round-trip.

**The mock ignores `LOG_LEVEL`.** Filtering (next section) is a runtime/sink
concern; the mock captures *every* call regardless of any threshold, so tests
are deterministic and independent of deployment tuning. A test can assert on a
`debug` line even when production would drop it.

## Filtering via `LOG_LEVEL`

The minimum level is a **runtime value**, read from the
[`.env` layer](../configuration.md#reserved-keys) under the reserved key
`LOG_LEVEL` (`trace`/`debug`/`info`/`warn`/`error`/`fatal`, or `off` to silence
everything). It is **not** in `config.{env}.ck` — that file is for resolution
(which sink), not values (how loud).

```
# .env.prod
LOG_LEVEL=warn       # drop trace/debug/info; keep warn/error/fatal
```

The runtime reads `LOG_LEVEL` once at startup and enforces the threshold around
every `Log::<level>(...)` call site — the same mechanism that
[mode-gates `Meta` emission](effect_meta.md#mode-gated-emission). A call below
the threshold skips the sink write; **default is `info`** when `LOG_LEVEL` is
unset (so `trace`/`debug` are off by default). Filtering skips the I/O, not the
argument evaluation — `Log::debug("x: " + show(x))` still builds the string
before the level check, so genuinely hot paths should guard the call, not rely
on the filter.

Because `LOG_LEVEL` is a runtime value, verbosity changes per environment with
no recompile — a deployment exports `LOG_LEVEL=debug` to override the file
(precedence in [../configuration.md](../configuration.md#precedence)). This is
why filtering is *not* compile-time elision and *not* gated by the run-mode
system: run-modes gate `Meta`, `LOG_LEVEL` gates `Log`, and the two are
independent knobs.

## Standard providers

`Log` ships **three** production sinks — which is why
[the greeter](../../tests/corpus_test_run/greeter/Main.ck) and
[the todo config](../../tests/corpus_parked/todo/config.dev.ck) describe `Log` as
"having several sinks" and select one with `Log <- StdoutLog`. With more than
one implementation, resolution requires the environment's config to pick one
([../effects.md](../effects.md#resolving-an-effect-to-a-provider)):

| Provider | Sink |
|---|---|
| `mod StdoutLog provides Log` | standard output |
| `mod StderrLog provides Log` | standard error |
| `mod FileLog provides Log` | a log file |

All three are **leaf providers** — they render a `LogLine` to text and write it
to their sink via the native floor, with the leaf-only effect budget
(`Alloc`/`Meta`/`Panic` and nothing else). A leaf `Log` provider therefore
**cannot** call `Proc::env` to read its own configuration — which is the
deliberate security property in [../configuration.md](../configuration.md#why-this-split-is-a-security-boundary-not-just-tidiness),
and the reason `LOG_LEVEL` is a runtime-applied reserved key rather than
something `FileLog` reads itself.

Each provider writes its own `test fn`s proving it reaches its sink; for
*consumers*, all three inherit `Log`'s `test {}` mock — testing routes through
the interface, with no `config.test.ck`
([../effects.md](../effects.md#resolving-an-effect-to-a-provider)).

### Customizing the mock without a provider

To give a test different mock behavior, do **not** redefine `Log` (a second
`effect Log` is an [E0501 name collision](../effects.md#name-uniqueness)) and do
not bind a provider. Derive a test-only effect with `with`, which reuses `Log`'s
interface and replaces only the mock:

```
effect ExtraTestLog with Log { test { ... } }

test fn f(l: ExtraTestLog) { ... }   // names the derived effect
```

`ExtraTestLog` is a new, unique name, so it does not collide with `Log`. Same
`with` semantics as records: replace the named members, keep the rest
([../actors.md](../actors.md#test), [../effects.md](../effects.md#custom-mocks)).

## `Log` vs `Meta`

The two are complementary channels with different audiences:

- **`Log`** — *humans* reading text. Free-form messages, severity levels, log
  files. Tuned by `LOG_LEVEL`.
- **[`Meta`](effect_meta.md)** — *machines* (and the AI) reading structured
  events. Closed schema, typed payloads, correlation IDs. Gated by run-mode.

There is intentionally **no automatic forwarding** between them. Writing to
`Log` does not emit a `Meta` event; the author chooses the channel per call
site. A program in development emits both — `Log::info("...")` for the developer
tailing the file, `Meta::emit(...)` for the AI on the substrate — and a
production system turns one down (`LOG_LEVEL=warn`) without touching the other.

**There are no structured fields on `Log`.** A `Log::info_with(msg, fields)`
variant was considered and rejected: structured, queryable data is exactly what
`Meta` is for. `Log` stays string-only so the boundary stays sharp — if you
reach for fields, you are in `Meta`'s territory. This keeps `Log` the language's
honest nod to "humans grep log files" without it drifting into a second,
weaker telemetry path.

## What is locked

- **Six levels**: `trace`, `debug`, `info`, `warn`, `error`, `fatal`, totally
  ordered low→high.
- **`fatal` is inert** — a level, never a crash/exit. Failure stays `Panic`'s.
- **`msg: String`** (non-empty); no empty log lines.
- **Operations are rowless**; sinks live in providers.
- **`LogLevel` and `LogLine`** types, with the mock recording `entries: List<LogLine>`.
- **String-only**: no structured-fields variant; structure is `Meta`'s job.
- **Three standard providers**: `StdoutLog`, `StderrLog`, `FileLog`, all leaf.
- **Filtering** via the `LOG_LEVEL` runtime value (default `info`), applied by
  the runtime; independent of the run-mode system; not in `config.{env}.ck`.

## What is pending design

- **Custom-sink tuning.** A user `provides Log` sink that needs its own values
  (a file path, a rotation size) hits the cross-cutting provider value-injection
  gap — see [../configuration.md](../configuration.md#what-is-pending-design).
  `LOG_LEVEL` is settled because it is a reserved runtime key; a sink's *own*
  parameters are not.
- **Log line metadata.** Whether the runtime stamps each `LogLine` with a
  timestamp / `TraceId` for sinks to render is open; the *captured* shape
  (`level`, `message`) is locked, additions would be runtime-attached fields the
  mock need not record.

## See also

- [../configuration.md](../configuration.md) — the `.env` layer and the `LOG_LEVEL` reserved key.
- [../effects.md](../effects.md) — effect mechanics, the `test` block, resolution.
- [effect_meta.md](effect_meta.md) — the structured-events sibling channel.
- [effect_panic.md](effect_panic.md) — failure transport; why `fatal` is not it.
- [../../tests/corpus_test_run/greeter/Main.ck](../../tests/corpus_test_run/greeter/Main.ck) — the minimal `Log` consumer + test.
