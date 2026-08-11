// freestanding_actor — the FS7a gate (stdlib.md §8): a trivial actor runs
// FREESTANDING, its whole single-actor lifecycle driven by the CkLang
// `stdlib::Supervisor` instead of the Rust `ck_rt_run_actor`.
//
// The compiler hoists this `spawn` body as an ordinary emitted behavior fn
// and the entry calls `Supervisor::run(FuncAddr(behavior))`: run() installs
// the actor's arena (Arena.ck over `Alloc::os_acquire`), adopts it into the
// current-arena cell, calls the behavior through LC7's indirect pair, then —
// via `defer`, so the crash path reclaims too — evicts the cell and releases
// the region wholesale (`Alloc::os_release`, one munmap, no per-object
// free).
//
// The body allocates ON PURPOSE: the runtime concat needs a fresh block from
// the actor's arena, so the printed line proves install + adopt really ran
// before the behavior. Printing rides `Floor::write_bytes` (the raw syscall leaf) —
// `Log::info` would compose too (StdoutLog is live CkLang since FS3), but the
// bare leaf keeps this stone about the SUPERVISOR, not about DI.
//
// Since FS7b the run also emits the full 5-event lifecycle + arena stream
// (ActorSpawned root/child → ActorDespawned → ArenaHighWater →
// ArenaReclaimed) through the lowered `Meta.ck` — host-readable,
// shape-identical to the libc actor's stream. Gated by
// `ck_driver/tests/freestanding_actor_run.rs` (prints `actor ran`, exit 0,
// empty NEEDED, `nm -u` empty, no `ck_rt` symbols, munmap on the run path)
// + `freestanding_actor_events_run.rs` (the stream, field by field, and the
// libc shape diff).

mod Main

actor Main {
  fn spawn() -> Unit {
    let s: String = "actor " ++ "ran\n";
    let out_len = Bytes::str_len(s);
    Floor::write_bytes(1::i64, Bytes::of_str(s), out_len::i64);
  }
  test {}
}
