// Main — config-driven provider selection (slice E1), the runnable case.
//
// `Log::info` names the `Log` *interface* (docs/stdlib/effect_log.md), and this
// app's build closure has TWO providers of `Log`: the stdlib `StdoutLog` sink
// and the local `NullLog` sink (NullLog.ck). Two providers is a resolution tie
// the compiler will NOT silently break (docs/effects.md · "Resolving an effect
// to a provider"), so the active environment's `config.dev.ck` picks one with
// `Log <- StdoutLog`. That single binding is what makes this a complete,
// runnable program: it dispatches `Log::info` to `StdoutLog`, which writes the
// line to stdout. Remove the binding and the very same call is an E0504
// ambiguity — that is the sibling `config_di_ambiguous` corpus app.
//
// `main` is `-> Unit` and calls one interface op, mirroring the interface-
// dispatch golden (ck_driver/tests/log_interface_run.rs); the only new thing
// here is the second provider that forces the config tie-break.

mod Main

fn main() -> Unit effect Log {
  Log::info("config selected StdoutLog")
}
