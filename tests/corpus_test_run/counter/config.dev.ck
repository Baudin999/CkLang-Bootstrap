// config.dev.ck — pick the `Log` provider for the production path (the same
// tie-break greeter/ ships): Counter's `announce*` fns name the `Log` interface,
// which has 2+ sinks, so resolution needs one chosen. Dev writes to stdout.

config {
  Log <- StdoutLog
}
