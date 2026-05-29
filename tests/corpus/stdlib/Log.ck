// Log — six-level human-readable logging effect. Canonical spec:
// docs/stdlib/effect_log.md.
//
// Operations are ROWLESS — the capability IS the effect; the sink lives in
// the provider (docs/effects.md). The interface has multiple production
// providers (`StdoutLog`, `StderrLog`, `FileLog`) so a project that wants
// `Log` for production must pick one in `config.{env}.ck` (see greeter app).
// The test path resolves the bundled mock automatically.
//
// `fatal` is a LOG LEVEL, not a failure. `Log::fatal(...)` writes the
// highest-severity line and RETURNS Unit NORMALLY — it does not crash,
// exit, unwind, or transfer control. Crashing is exclusively `Panic::raise`
// and `Assert::guard`; ending the process is `Proc::exit`. `fatal` exists
// for the human-readable line a program emits *right before* it raises or
// the supervisor kills the actor — the text companion to the structured
// `PanicRaised` meta event. Keeping `fatal` inert preserves the rule that
// one mechanism (`Panic`) owns failure: logging never doubles as control
// flow.

mod Log

// --- LogLevel — severity, ordered low → high ------------------------------
//
// The total order trace < debug < info < warn < error < fatal is what
// `LOG_LEVEL` filtering compares against (docs/configuration.md).

data LogLevel composes Equals {
  Trace,
  Debug,
  Info,
  Warn,
  Error,
  Fatal,
}

// --- LogLine — one captured log line --------------------------------------
//
// Its severity and its message. This is what the test mock records;
// production sinks render it to text.

record LogLine composes Equals {
  level:   LogLevel,
  message: String,
}

// --- The Log effect -------------------------------------------------------
//
// `msg` is `String` (structurally non-empty per docs/stdlib/type_strings.md),
// so `Log::info("")` is a compile error: a log line with no text is never
// useful.
//
// The mandatory in-memory test mock records every line — level and message
// — into one ordered list. Filtering by `LOG_LEVEL` is a runtime/sink
// concern: the mock captures EVERY call regardless of any threshold so
// tests are deterministic and independent of deployment tuning.

effect Log {
  /// <summary>Emit a line at the given level. `msg` is non-empty by the `String` rule.</summary>
  fn trace(msg: String) -> Unit
  fn debug(msg: String) -> Unit
  fn info(msg: String)  -> Unit
  fn warn(msg: String)  -> Unit
  fn error(msg: String) -> Unit
  fn fatal(msg: String) -> Unit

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
}
