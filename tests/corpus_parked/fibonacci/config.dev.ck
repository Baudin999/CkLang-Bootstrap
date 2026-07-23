// config.dev.ck — the dev-environment provider selection for the Fibonacci app.
//
// `Main` logs its two Fibonacci numbers through the `Log` interface, so
// resolution is callee-driven and needs a tie-break: `Log` ships three sinks
// (`StdoutLog`, `StderrLog`, `FileLog` — docs/stdlib/effect_log.md · "Standard
// providers"). This one line is what makes Fibonacci a complete, runnable
// program, exactly as in greeter/, route/, and calc/ (docs/effects.md ·
// "Resolving an effect to a provider"). The `Fib` module is pure, so nothing else
// needs binding.
//
// RESOLUTION only — no `.env`: `LOG_LEVEL` defaults to `info`
// (docs/stdlib/effect_log.md · "Filtering via LOG_LEVEL"), which is what this
// app wants. Tests consult neither file: the `Fib` functions are pure and resolve
// no effect, and a `Log`-using test would get the bundled mock implicitly.

config {
  // Among { StdoutLog, StderrLog, FileLog }: dev writes the numbers to stdout.
  Log <- StdoutLog
}
