// freestanding_log — the FS3 vehicle (stdlib.md §8, Phase FS-2, the payoff).
//
// The first freestanding program that prints through a REAL CkLang `Log`
// provider — not a compiler intrinsic. `Log::info("Hello, world")` dispatches to
// its sole provider `StdoutLog::info` (resolution is callee-driven,
// docs/effects.md · "Resolving an effect to a provider"), whose body is now real
// CkLang: `Floor::write_bytes(1, …)`. That bottoms out in ONE `write`(1) syscall the
// compiler emits via the hand-asm `ck_syscall` trampoline — no libc, no Rust
// std, no `ck_rt`. Dispatch + user-fn emission + the syscall leaf are the SAME
// code path the libc `fn main` uses; only the entry wrapper (`ck_entry`) and the
// `-nostdlib` link differ.
//
// Resolves against the LIVE freestanding stdlib (tests/corpus/stdlib), which
// ships `Log.ck`/`Log.ckh` (the effect + `LogLevel`/`LogLine`), the rewritten
// CkLang `StdoutLog.ck`, and `Sys.ck`/`Sys.ckh`. Gated by
// `ck_driver/tests/freestanding_log_run.rs`.
//
// FS3 writes the RAW message (`Hello, world`, no level prefix): the formatted
// `[INFO] ` provider needs `String::concat` and rides the operators arc, not
// this cascade.

mod Main

fn main() -> Unit effect Log {
  Log::info("Hello, world")
}
