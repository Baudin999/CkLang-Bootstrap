// config.dev.ck — the dev-environment provider selection for the Calc app.
//
// `Main` logs its outcomes through the `Log` interface, so resolution is
// callee-driven and needs a tie-break: `Log` ships three sinks (`StdoutLog`,
// `StderrLog`, `FileLog` — docs/stdlib/effect_log.md · "Standard providers").
// This one line is what makes Calc a complete, runnable program, exactly as in
// greeter/ and route/ (docs/effects.md · "Resolving an effect to a provider").
// The `Calc` module is pure, so nothing else needs binding.
//
// RESOLUTION only — no `.env`: `LOG_LEVEL` defaults to `info`
// (docs/stdlib/effect_log.md · "Filtering via LOG_LEVEL"), which is what this
// app wants. Tests consult neither file: `evaluate` is pure and resolves no
// effect, and a `Log`-using test would get the bundled mock implicitly.

config {
  // Among { StdoutLog, StderrLog, FileLog }: dev writes outcomes to stdout.
  Log <- StdoutLog
}
