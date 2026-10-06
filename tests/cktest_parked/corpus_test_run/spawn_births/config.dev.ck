// config.dev.ck — pick the `Log` provider (the same tie-break `greeter/` ships):
// `Widget::spawn` names the `Log` interface, which has 2+ sinks, so resolution
// needs one chosen. Dev writes to stdout.

config {
  Log <- StdoutLog
}
