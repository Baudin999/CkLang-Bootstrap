// let_log — the R2a vehicle (stdlib.md §9.5, the run-path `let` slice, effect half).
//
// A freestanding `-> Unit` `fn main` that binds a STRING local with `let`, then
// reads it back as the argument of an effect call. `let msg = "…"` binds the
// two-word `(ptr, len)` `String` slot (the multi-word local case); `Log::info(msg)`
// reads that slot as its argument — proving a `String` `let` survives the block
// walk and flows into an effect-call argument through `emit_effect`'s statement
// loop (the `-> Unit` effect walker, the twin of `let_int`'s value walker).
//
// `Log::info` dispatches to its sole provider `StdoutLog::info`, whose body is
// real CkLang `Floor::write_bytes(1, …)` — ONE `write`(1) syscall via the hand-asm
// `ck_syscall` trampoline, no libc, no Rust std, no `ck_rt`. The captured stdout
// is exactly the bound literal's bytes.
//
// Resolves against the LIVE freestanding stdlib (tests/corpus/stdlib), which
// ships `Log.ck`/`Log.ckh`, the CkLang `StdoutLog.ck`, and `Sys.ck`/`Sys.ckh`.
// Gated by `ck_driver/tests/let_log_run.rs`.

mod Main

fn main() effect Log -> Unit {
  let msg = "bound and printed\n";
  Log::info(msg);
}
