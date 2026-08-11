// config.dev.ck — pick the `Log` provider (the counter precedent): the
// Requester's announce helper names the `Log` interface; dev writes to stdout.

config {
  Log <- StdoutLog
}
