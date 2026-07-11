// freestanding_crash_meta — the FS6 headline gate (stdlib.md §8, plan.md §3
// row 9): a freestanding program emits a HOST-READABLE meta record whose wire
// framing is genuinely CkLang.
//
// `fn main` calls the CkLang meta floor `Meta::crashed(7)` — the bootstrap
// per-event emit fn. It `openat`s the run's `meta.stream` (relative to the
// container CWD) and frames one `ActorCrashed` record (wire tag 10) into an
// `mmap`'d region with `Floor::store` word writes, then `Floor::write_bytes`
// appends its 37 bytes. No libc, no Rust std, no `ck_rt`: the binary's only asm
// is the `ck_syscall` trampoline; the wire codec that was `ck_rt::wire::frame`
// in Rust is now lowered CkLang (`Meta.ck`).
//
// The host decodes the stream with the SAME unchanged reader (`ck_driver::meta`
// / `ck_rt::wire::read_record`) and asserts the `ActorCrashed` fields — bit
// compatibility is the contract. Gated by
// `ck_driver/tests/freestanding_crash_meta_run.rs`.

mod Main

fn main() -> Unit {
  Meta::crashed(7);
}
