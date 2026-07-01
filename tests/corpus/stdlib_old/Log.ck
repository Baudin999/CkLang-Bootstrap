// Log — impl: the self-specifying `effect Log` and its bundled test mock. The
// public supporting types (`LogLevel`, `LogLine`) and the module prose live in
// Log.ckh. `msg` is `String` (structurally non-empty), so `Log::info("")` is a
// compile error. The mandatory in-memory test mock records every line — level
// and message — into one ordered list; filtering by `LOG_LEVEL` is a
// runtime/sink concern, so the mock captures EVERY call regardless of threshold,
// keeping tests deterministic.

mod Log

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
