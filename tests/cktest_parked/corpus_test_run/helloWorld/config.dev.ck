// config.dev.ck — the dev-environment provider selection for hello-world.
//
// `Main.ck` prints through the `Log` *interface* (`spawn` declares `effect Log`),
// so resolution is callee-driven (docs/effects.md · "Resolving an effect to a
// provider"). `Log` ships three sinks — `StdoutLog`, `StderrLog`, `FileLog`
// (docs/stdlib/effect_log.md · "Standard providers") — so the interface has more
// than one implementation, and there is no silent default: only `Meta` carries a
// built-in provider. Every other effect with 2+ implementations is a resolution
// error until a config picks one. This one line is what makes hello-world a
// complete, runnable program rather than an ambiguous one.
//
// This file is RESOLUTION only. How loud `Log` is (the minimum level) would be a
// runtime *value* in a `.env.dev` (docs/configuration.md), never here — and
// hello-world ships none, because `LOG_LEVEL` defaults to `info`
// (docs/stdlib/effect_log.md · "Filtering via LOG_LEVEL"), which is what it
// wants. Defaults suffice, so the values layer stays empty.
//
// A test would consult neither file: `Log` resolves to its bundled `test {}`
// mock implicitly. This config is the *production* path only.

config {
  // Among { StdoutLog, StderrLog, FileLog }: dev writes the greeting to stdout.
  Log <- StdoutLog
}
