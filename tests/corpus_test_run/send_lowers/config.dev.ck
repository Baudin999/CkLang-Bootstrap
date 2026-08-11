// config.dev.ck — pick the `Log` provider (the same tie-break greeter/ ships):
// `Sink::announce` names the `Log` interface, which has 2+ sinks, so
// resolution needs one chosen. Dev writes to stdout.

config {
  Log <- StdoutLog
}
