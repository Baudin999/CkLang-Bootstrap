// config.dev.ck — the dev-environment provider selection for the Greeter app.
//
// Greeter names the `Log` *interface* (Main.ck: `greet` declares `effect Log`),
// so resolution is callee-driven (docs/effects.md · "Resolving an effect to a
// provider"). `Log` ships three sinks — `StdoutLog`, `StderrLog`, `FileLog`
// (docs/stdlib/effect_log.md · "Standard providers") — so the interface has
// more than one implementation, and resolution needs a tie-break. There is no
// silent default: only `Meta` has a built-in provider; every other effect with
// 2+ implementations is a resolution error until a config picks one. So this
// one line is what makes Greeter a complete, runnable program rather than an
// ambiguous one.
//
// This file is RESOLUTION only. How loud `Log` is (the minimum level) would be
// a runtime *value* in a `.env.dev` (docs/configuration.md), never here — but
// Greeter ships none, because `LOG_LEVEL` defaults to `info`
// (docs/stdlib/effect_log.md · "Filtering via LOG_LEVEL") and that is exactly
// what this app wants. Defaults suffice, so the values layer stays empty.
//
// Tests consult neither file: `Log` resolves to its bundled `test {}` mock
// implicitly (docs/effects.md · "Resolving an effect to a provider"), and the
// mock ignores `LOG_LEVEL`. This config is the *production* path only.

config {
  // Among { StdoutLog, StderrLog, FileLog }: dev writes greetings to stdout.
  Log <- StdoutLog
}
