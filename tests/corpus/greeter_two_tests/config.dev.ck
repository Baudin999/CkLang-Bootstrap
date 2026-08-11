// config.dev.ck — dev-environment provider selection, identical to the greeter's.
//
// `Log` ships several sinks, so the interface needs a tie-break; dev writes to
// stdout. Tests consult neither file — `Log` resolves to its bundled `test {}`
// mock implicitly — so this is the production path only.
config {
  Log <- StdoutLog
}
