// NullLog — a no-op `Log` sink: it accepts every line and discards it (the
// common "null logger" provider shape). Its role in this corpus app is to give
// `Log` a SECOND provider alongside the stdlib `StdoutLog`, so resolving the
// `Log` interface is a genuine multi-provider tie that `config.dev.ck` must
// break (docs/effects.md · "Resolving an effect to a provider").
//
// A provider module needs no `.ckh` header — the effect's contract IS the header
// (docs/modules.md · "Provider modules"). Each operation mirrors `Log`'s
// contract (every op, `(msg: String) -> Unit`) with an empty body: discarding a
// line is doing nothing. These are ordinary CkLang bodies, not floor
// `= intrinsic` leaves — NullLog has no native side effect to reach for.

mod NullLog provides Log

fn trace(msg: String) -> Unit { }
fn debug(msg: String) -> Unit { }
fn info(msg: String)  -> Unit { }
fn warn(msg: String)  -> Unit { }
fn error(msg: String) -> Unit { }
fn fatal(msg: String) -> Unit { }
