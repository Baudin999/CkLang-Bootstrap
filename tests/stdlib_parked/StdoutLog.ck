// StdoutLog — a production provider of the `Log` effect that writes lines to
// standard output. `mod Name provides Effect` is a header clause: the file IS
// the provider, and its top-level `fn`s are the operation implementations (no
// `.ckh` header — the effect's contract is the header; see
// docs/modules.md#provider-modules-mod-name-provides-effect). Among `Log`'s
// production providers it is the simplest; a project picks it (or another) per
// environment in config.{env}.ck when several exist.
//
// FREESTANDING (FS3, stdlib.md §8): each operation is now REAL CkLang over the
// `Floor::write_bytes(1, …)` syscall leaf over the String's ABI words
// (`Bytes::of_str`/`str_len`) — no `= intrinsic`, no `ck_rt` symbol. A
// `String` is a `(ptr, len)` pair, so `Floor::write_bytes(1, Bytes::of_str(msg), Bytes::str_len(msg))` marshals to the Linux
// `write`(1) syscall (fd 1 = stdout) through the hand-asm `ck_syscall`
// trampoline. `Log::info(...)` therefore does CkLang work — dispatch → this fn →
// one syscall — down to a single `write` the compiler emitted, with no libc.
//
// FS3 writes the RAW message only. The FORMATTED provider (the `[INFO] ` level
// prefix + `msg` + `"\n"`) needs `String::concat` and rides the operators arc
// (P2_5 gap I), NOT this cascade (stdlib.md §8, the FS2/FS3 note).
//
// The six operations mirror `effect Log`'s contract one-for-one (every op,
// `(msg: String) -> Unit`). `msg` is `String` (structurally non-empty), so
// `StdoutLog::info("")` is a compile error exactly as for the effect contract.

mod StdoutLog provides Log

/// <summary>Write a `trace`-level line to stdout (raw message, one `write`(1) syscall).</summary>
fn trace(msg: String) -> Unit { Floor::write_bytes(1, Bytes::of_str(msg), Bytes::str_len(msg)) }

/// <summary>Write a `debug`-level line to stdout (raw message, one `write`(1) syscall).</summary>
fn debug(msg: String) -> Unit { Floor::write_bytes(1, Bytes::of_str(msg), Bytes::str_len(msg)) }

/// <summary>Write an `info`-level line to stdout (raw message, one `write`(1) syscall).</summary>
fn info(msg: String) -> Unit { Floor::write_bytes(1, Bytes::of_str(msg), Bytes::str_len(msg)) }

/// <summary>Write a `warn`-level line to stdout (raw message, one `write`(1) syscall).</summary>
fn warn(msg: String) -> Unit { Floor::write_bytes(1, Bytes::of_str(msg), Bytes::str_len(msg)) }

/// <summary>Write an `error`-level line to stdout (raw message, one `write`(1) syscall).</summary>
fn error(msg: String) -> Unit { Floor::write_bytes(1, Bytes::of_str(msg), Bytes::str_len(msg)) }

/// <summary>Write a `fatal`-level line to stdout. `fatal` is a LOG LEVEL, not a
/// failure — it writes the highest-severity line and returns `Unit` normally
/// (raw message, one `write`(1) syscall).</summary>
fn fatal(msg: String) -> Unit { Floor::write_bytes(1, Bytes::of_str(msg), Bytes::str_len(msg)) }
