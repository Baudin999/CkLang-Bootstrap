// StdoutLog — a production provider of the `Log` effect that writes lines to
// standard output. `mod Name provides Effect` is a header clause: the file IS
// the provider, and its top-level `fn`s are the operation implementations (no
// `.ckh` header — the effect's contract is the header; see
// docs/modules.md#provider-modules-mod-name-provides-effect). Among `Log`'s
// production providers it is the simplest; a project picks it (or another) per
// environment in config.{env}.ck when several exist.
//
// The six operations mirror `effect Log`'s contract one-for-one (every op,
// `(msg: String) -> Unit`). Each body is `= intrinsic`: the real fd-1 write is a
// native-leaf concern that lands with the runtime floor, so codegen binds each
// call to the floor write primitive (registered floor ops `StdoutLog::trace` …
// `StdoutLog::fatal`; the target stays out of source, swappable under
// self-hosting). `msg` is `String` (structurally non-empty), so
// `StdoutLog::info("")` is a compile error exactly as for the effect contract.

mod StdoutLog provides Log

/// <summary>Write a `trace`-level line to stdout (native fd-1 write, floor leaf).</summary>
fn trace(msg: String) -> Unit = intrinsic

/// <summary>Write a `debug`-level line to stdout (native fd-1 write, floor leaf).</summary>
fn debug(msg: String) -> Unit = intrinsic

/// <summary>Write an `info`-level line to stdout (native fd-1 write, floor leaf).</summary>
fn info(msg: String) -> Unit = intrinsic

/// <summary>Write a `warn`-level line to stdout (native fd-1 write, floor leaf).</summary>
fn warn(msg: String) -> Unit = intrinsic

/// <summary>Write an `error`-level line to stdout (native fd-1 write, floor leaf).</summary>
fn error(msg: String) -> Unit = intrinsic

/// <summary>Write a `fatal`-level line to stdout. `fatal` is a LOG LEVEL, not a
/// failure — it writes the highest-severity line and returns `Unit` normally
/// (native fd-1 write, floor leaf).</summary>
fn fatal(msg: String) -> Unit = intrinsic
