// Console — impl: the self-specifying `effect Console` and its bundled test
// mock. The supporting type (`ConsoleWrite`) and the module prose live in
// Console.ckh. `s` is `String` (structurally non-empty), so `Console::out("")`
// is a compile error exactly as for `Log`.
//
// The mock records every WRITE — its stream and its text — into one ordered
// list. It is DECLARED, not dispatched to: a `test fn` calling `Console::line`
// reaches `StdioConsole`, exactly as `Log::info` reaches `StdoutLog` at the
// same position (measured 2026-08-18; Console.ckh says so at length). It is
// here because the `test` block is part of an `effect`'s contract, and it is
// what the mock WOULD record the day the test path selects it.
//
// It does not fake reads, and would not want to: `read_line` runs the real
// `Stdio` scanner, which touches fd 0 only when the buffered chunk is spent,
// so `Stdio::script` over a pre-filled buffer IS scripted console input.

mod Console

effect Console {
  /// <summary>Write `s` to standard output, no newline. Non-empty by the `String` rule.</summary>
  fn out(s: String) -> Unit

  /// <summary>Write `s` to standard output followed by a newline.</summary>
  fn line(s: String) -> Unit

  /// <summary>Write `s` to standard error followed by a newline.</summary>
  fn err_line(s: String) -> Unit

  /// <summary>Read one line into `out`. The length lands at `ctl[32]` — `-1` at
  /// end of input — because an operation cannot return one (Console.ckh).</summary>
  fn read_line(ctl: Region, buf: Region, out: Region) -> Unit

  test {
    state {
      writes: List<ConsoleWrite> = [],
    }

    fn out(s: String) -> Unit      { writes.append(ConsoleWrite { to: 1, text: s }) }
    fn line(s: String) -> Unit     { writes.append(ConsoleWrite { to: 1, text: s }) }
    fn err_line(s: String) -> Unit { writes.append(ConsoleWrite { to: 2, text: s }) }

    // Not faked: the real scanner over the caller's own buffer. With `cap` at 0
    // the refill is a 0-byte read, so a seeded `buf` IS the script and what
    // follows it is end of input.
    fn read_line(ctl: Region, buf: Region, out: Region) -> Unit {
      Stdio::read_line(ctl, buf, out);
    }

    seed fn clear() -> Unit { writes.clear() }
  }
}
