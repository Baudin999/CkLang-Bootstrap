// config.dev.ck — the dev-environment provider selection for the Todo app.
//
// Config exists for ONE job: to break a tie when an effect (interface) has more
// than one implementation in the build. It is not a mandatory binding layer —
// an effect with a single implementation resolves on its own, and naming a
// concrete provider in a function's row needs no config at all
// (docs/effects.md · "Resolving an effect to a provider").
//
// So this file binds only the effects the Todo app uses that genuinely have a
// choice to make:
//
//   - `Sql`  has two providers — `SqliteEngine` (embedded, file-backed) and
//            `PgClient` (server, socket-backed). Dev picks the embedded one.
//   - `Log`  ships three sinks — `StdoutLog`, `StderrLog`, `FileLog`
//            (docs/stdlib/effect_log.md · "Standard providers"). Dev logs to stdout.
//
// This file is RESOLUTION only — which implementation. How those implementations
// are *tuned* (the `Log` minimum level) is a different layer: the `LOG_LEVEL`
// runtime value in the sibling `.env.dev`, never here (docs/configuration.md).
//
// `TaskStore` is NOT bound here: it has exactly one implementation
// (`TodoSqlite`, which `provides TaskStore`), so it resolves with no tie to
// break. Listing it would be noise — there is nothing to choose.
//
// `Meta` (and `Panic`, which desugars onto it) ships a built-in default
// provider, so it is never bound here either (docs/effects.md · "The Meta
// effect and its default provider").
//
// A different environment writes a different config and changes nothing else:
// `config.prod.ck` might select `Sql <- PgClient` and `Log <- FileLog`. The
// application code in Main.ck is identical across environments — that is the
// whole point of naming the interface.

config {
  // Among { SqliteEngine, PgClient }: dev runs the embedded SQLite engine
  // (docs/stdlib/effect_sql.md · "Embedded SQLite — a floor provider"). It is
  // the floor provider TodoSqlite's `effect Sql` ops resolve to.
  Sql <- SqliteEngine

  // Among { StdoutLog, StderrLog, FileLog }: dev writes log lines to stdout
  // (docs/stdlib/effect_log.md · "Standard providers"). HOW LOUD it logs is
  // not decided here — see `.env.dev` (`LOG_LEVEL`).
  Log <- StdoutLog
}
