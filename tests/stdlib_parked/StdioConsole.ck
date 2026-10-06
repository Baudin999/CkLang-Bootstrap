// StdioConsole — the production provider of the `Console` effect: the real
// descriptors, fd 0/1/2. `mod Name provides Effect` is a header clause — the
// file IS the provider and its top-level `fn`s are the operation
// implementations, so there is no `.ckh`: the effect's contract is the header
// (the shape `StdoutLog.ck` and `NullLog.ck` already carry).
//
// Every body is one call into `Stdio`, which is one syscall (two for the
// newline forms). Nothing is added here — no buffering, no framing, no level
// prefix — because the provider's whole job is to say WHICH sink, and `Stdio`
// already says how. A project that wants the console discarded writes the
// `NullLog`-shaped sibling and picks between them in `config.{env}.ck`.
//
// FREESTANDING, like every other provider in this tree: no `= intrinsic`, no
// `ck_rt` symbol, no libc. `Console::line(...)` is dispatch → this fn →
// `Stdio::line` → two `write`(1) syscalls the compiler emitted.

mod StdioConsole provides Console

/// <summary>Write `s` to standard output (fd 1), no newline — one syscall.</summary>
fn out(s: String) -> Unit = Stdio::out(s)

/// <summary>Write `s` to standard output followed by a newline — two syscalls,
/// never a concatenation (Stdio.ckh: `++` allocates).</summary>
fn line(s: String) -> Unit = Stdio::line(s)

/// <summary>Write `s` to standard error (fd 2) followed by a newline.</summary>
fn err_line(s: String) -> Unit = Stdio::err_line(s)

/// <summary>Read one line of standard input into `out`, its length left at
/// `ctl[32]` (`-1` at end of input) — an operation cannot return one, see
/// Console.ckh.</summary>
fn read_line(ctl: Region, buf: Region, out: Region) -> Unit {
  Stdio::read_line(ctl, buf, out);
}
