// config.dev.ck — dev provider selection for the Todo (effect) app.
//
// `TaskStore` has one implementation (TodoMem), so it is not listed — there is
// nothing to choose. Only `Log` (three sinks) needs a pick.

config {
  // Among { StdoutLog, StderrLog, FileLog }: dev writes to stdout.
  Log <- StdoutLog
}
