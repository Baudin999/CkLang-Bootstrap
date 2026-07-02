// config.dev.ck — dev provider selection for the snake server.
//
// `Net` has a single production provider (`SocketNet`), so it resolves with no
// line here (provider_binding_config · one impl -> use it). `Socket`'s production
// provider is a syscall-backed TCP transport that is still deferred floor
// (Socket.ckh), so a full dev RUN is not wired yet — the TEST path, which resolves
// every effect to its bundled mock, is what runs today. `Log` ships three sinks,
// so the one real choice to make here is naming one.

config {
  // Among { StdoutLog, StderrLog, FileLog }: dev writes to stdout.
  Log <- StdoutLog
}
