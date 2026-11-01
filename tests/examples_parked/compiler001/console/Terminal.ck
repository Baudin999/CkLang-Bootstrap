// Terminal — the terminal, as an effect. A caller names `effect console::Terminal` and
// never learns what answers; `Console` does (config.dev.ck).
//
// Output is built a line at a time and reaches the terminal only when the line
// ends, so two writers can never interleave half-lines.

mod Terminal

effect Terminal {
  /// Append `text` to the line being built.
  fn write(text: String) -> Unit

  /// End the line. The terminal sees it now, whole.
  fn end_line() -> Unit

  /// The next line typed at the terminal, without its newline, into `into`.
  /// Answers its length; a line longer than `into` is refused, never cut.
  fn read_line(into: List<byte>) -> Int

  // The mock touches no terminal: output is discarded and every line read is
  // empty, so a test of a caller answers the same on every run.
  test {
    fn write(text: String) -> Unit {}
    fn end_line() -> Unit {}
    fn read_line(into: List<byte>) -> Int = 0
  }
}
