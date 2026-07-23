// config.dev.ck — the dev-environment provider selection for the route-parser app.
//
// The app uses one effect with a choice to make: `Log` (in Main.ck's `spawn`).
// `Log` ships three sinks — `StdoutLog`, `StderrLog`, `FileLog`
// (docs/stdlib/effect_log.md · "Standard providers") — so naming the interface
// is ambiguous until config breaks the tie. There is no silent default (only
// `Meta` has a built-in provider), so this one line is what makes the app
// runnable rather than a resolution error (docs/effects.md · "Resolving an
// effect to a provider").
//
// `Route` and `Parser` are pure regular modules — they declare and use no
// effects — so nothing about them appears here; config binds effects, not
// modules. This file is RESOLUTION only: there is no `.env.dev`, because `Log`'s
// loudness defaults to `info` (docs/stdlib/effect_log.md · "Filtering via
// LOG_LEVEL"), which is what this app wants.
//
// Tests consult neither file: the parser tests touch no effect at all, and even
// `Log` would resolve to its bundled `test {}` mock implicitly in a test
// (docs/effects.md · "Resolving an effect to a provider"). This config is the
// production path only.

config {
  // Among { StdoutLog, StderrLog, FileLog }: dev writes parse results to stdout.
  Log <- StdoutLog
}
