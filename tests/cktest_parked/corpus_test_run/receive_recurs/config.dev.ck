// config.dev.ck — the one effect with a choice to make is `Log`, which ships
// three sinks (docs/stdlib/effect_log.md · "Standard providers"). The count
// proof is a stdout line, so dev binds the stdout sink.

config {
  Log <- StdoutLog
}
