// Sys — impl: the OS syscall leaves. Public surface + prose in Sys.ckh. Each
// body is `= intrinsic` — codegen lowers the call to a raw `syscall` via the
// freestanding trampoline (`grep intrinsic` enumerates the trusted floor). The
// per-OS syscall NUMBER is a swappable codegen detail (stdlib.md §3), kept out
// of source: `ck_lower::codegen::resolution::syscall_spec` maps `Sys::write` →
// `write`(1), `Sys::openat` → `openat`(257), `Sys::close` → `close`(3),
// `Sys::write_bytes` → `write`(1) on Linux x86-64.

mod Sys

fn write(fd: Int, buf: String) -> Unit = intrinsic

fn openat(dirfd: Int, path: String, flags: Int, mode: Int) -> Int = intrinsic

fn close(fd: Int) -> Int = intrinsic

fn write_bytes(fd: Int, buf: Region, len: Int) -> Unit = intrinsic
