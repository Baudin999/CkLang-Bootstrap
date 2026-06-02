// config.dev.ck — the dev-environment provider selection for the Counter app.
//
// `Main`'s `receive<i64>` logs the total through the `Log` interface, so
// resolution is callee-driven and needs a tie-break: `Log` ships three sinks
// (`StdoutLog`, `StderrLog`, `FileLog` — docs/stdlib/effect_log.md · "Standard
// providers"), so naming the interface is ambiguous until config picks one.
// This one line is what makes Counter a complete, runnable program, exactly as
// in greeter/config.dev.ck (docs/effects.md · "Resolving an effect to a
// provider").
//
// RESOLUTION only — no `.env`: `LOG_LEVEL` defaults to `info`
// (docs/stdlib/effect_log.md · "Filtering via LOG_LEVEL") and `CK_TRANSPORT`
// defaults to `mailbox`, the v1 transport (docs/actors.md · "Inter-actor
// transport"), which is exactly what this app wants. Tests consult neither
// file: `Log` resolves to its bundled mock implicitly, and the message exchange
// the tests assert on runs over the in-memory mailbox regardless.

config {
  // Among { StdoutLog, StderrLog, FileLog }: dev writes the total to stdout.
  Log <- StdoutLog
}
