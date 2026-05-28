//! The non-interactive "load a file, spawn an actor, observe" path.
//!
//! Used by the corpus integration tests (`crates/ck_driver/tests/corpus.rs`)
//! and the REPL's `spawn` command, which share the same actor-decl lookup so a
//! corpus assertion exercises exactly the path the user gets at `ck --interactive`.
//! Order-1 caveat: the behavior body is still trivial (run-to-completion),
//! mirroring `Runtime::spawn`; the evaluator that runs the actor's real body
//! is order 2 (`docs/impl/runtime/R1-executor-core.md`).

use std::path::Path;

use ck_hir::ItemRef;
use ck_rt::{MetaEvent, Runtime};

use crate::load::{LoadedProgram, load_program};

/// What looking `name` up in a loaded module told us.
pub(crate) enum ActorLookup {
    /// The name is bound, and it names an `actor` declaration.
    Actor,
    /// The name is bound, but to something other than an actor (a `fn`, `type`,
    /// `const`, `module`). The kind word is carried so the error can name it.
    WrongKind(&'static str),
    /// The name is not bound in this module.
    Unknown,
}

/// Resolve `name` against `program`'s top-level symbol table.
pub(crate) fn lookup_actor(program: &mut LoadedProgram, name: &str) -> ActorLookup {
    let sym = program.interner.intern(name);
    let scope = program
        .modules
        .scope(program.module_id)
        .expect("loaded program must have its module's scope in the table");
    match scope.lookup(sym) {
        None => ActorLookup::Unknown,
        Some(entry) => match entry.item {
            ItemRef::Actor(_) => ActorLookup::Actor,
            other => ActorLookup::WrongKind(other.kind_str()),
        },
    }
}

/// Load `path`, resolve `actor` against its top-level decls, boot a fresh
/// runtime, spawn it, and return the recorded meta events. The lookup is the
/// same one the REPL uses, so a passing corpus test is also a green REPL.
///
/// # Errors
/// Returns a rendered diagnostic string if the file fails to load (lex / parse
/// / collect diagnostics fire), or a plain-language error if `actor` does not
/// name an actor decl in the loaded module.
pub fn run_actor(path: &Path, actor: &str) -> Result<Vec<MetaEvent>, String> {
    let mut program = load_program(path)?;
    match lookup_actor(&mut program, actor) {
        ActorLookup::Actor => {
            let mut runtime = Runtime::boot();
            runtime.spawn(actor, Box::new(|_ctx| {}));
            Ok(runtime.meta().events().to_vec())
        }
        ActorLookup::Unknown => Err(format!(
            "no actor named `{actor}` in module `{}`",
            program.module_name
        )),
        ActorLookup::WrongKind(kind) => Err(format!(
            "`{actor}` is a {kind}, not an actor (module `{}`)",
            program.module_name
        )),
    }
}
