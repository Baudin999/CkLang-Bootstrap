// config.dev.ck — the dev-environment resolution for the config_di app.
//
// `Log` has two providers in this app's closure — the stdlib `StdoutLog` and the
// local `NullLog` (NullLog.ck) — so the interface is ambiguous until a config
// picks one (docs/effects.md · "Resolving an effect to a provider"). This is
// RESOLUTION only (`Effect <- Provider`), never a runtime value (docs/
// configuration.md). Among { StdoutLog, NullLog }, dev logs to stdout.

config {
  Log <- StdoutLog
}
