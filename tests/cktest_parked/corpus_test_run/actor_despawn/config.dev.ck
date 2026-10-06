// config.dev.ck — both pages name the `Log` interface, which has 2+ sinks, so
// resolution needs one chosen. Dev writes to stdout.

config {
  Log <- StdoutLog
}
