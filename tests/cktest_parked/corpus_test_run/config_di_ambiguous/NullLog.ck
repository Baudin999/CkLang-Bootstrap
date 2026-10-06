// NullLog — a no-op `Log` sink (see config_di/NullLog.ck for the full note). It
// exists here only to make `Log` a two-provider interface, so that — with no
// `config.{env}.ck` to break the tie — the `Log::info` call in Main.ck is a
// genuine E0504 ambiguity.

mod NullLog provides Log

fn trace(msg: String) -> Unit { }
fn debug(msg: String) -> Unit { }
fn info(msg: String)  -> Unit { }
fn warn(msg: String)  -> Unit { }
fn error(msg: String) -> Unit { }
fn fatal(msg: String) -> Unit { }
