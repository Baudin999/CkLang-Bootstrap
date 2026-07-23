// config.dev.ck — dev provider selection for the Todo app.
//
// The only effect with a choice to make is `Log` (three sinks). The store is an
// actor, not an effect, so there is nothing else to bind.

config {
  // Among { StdoutLog, StderrLog, FileLog }: dev writes to stdout.
  Log <- StdoutLog
}
