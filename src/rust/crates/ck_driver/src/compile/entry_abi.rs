//! The program's entry, checked: **E0763** (it takes no arguments), **E0614**
//! (a `fn main` that is not the entry, when nothing is) and **E0608** (a booted
//! entry is exported). The entry itself is `config`'s `main`, else
//! `Main::main` (owner rulings, 2026-09-29), decided by the loader
//! ([`LoadedProject::entry`]) because the boot shell's hand-off is expanded
//! there.
//!
//! E0763. `crt/ck_start.s` is the whole contract between the image and the
//! program: `call ck_entry # ck_entry() -> i64 exit code in %rax`. The entry is
//! called with an EMPTY argument list, so a parameter names a value that has no
//! producer anywhere in the image — the declared frame claims one word the
//! caller never writes, which is Law 4 (exactness, both directions) failing in
//! the "declared > actual" direction. Anchored at the parameter's own name
//! (`tests/capability/fn_main_declares_a_parameter.cktest`); before, `ckc
//! check` called the program clean and codegen died with `unsupported Floor IR
//! form`. **Not gated on the entry asked.** `ckc test` never calls the entry,
//! but that makes the parameter unreachable rather than supplied — one law, no
//! test carve-out, the same reading `crate::door` takes of ruling #41. Run from
//! [`super::typecheck::run_type_cascade`], the one pass `ckc run` and `ckc
//! check` share.

use std::path::Path;

use ck_diag::Diagnostic;
use ck_load::{LoadedFile, LoadedKind, LoadedProject};
use ck_span::Span;
use ck_syntax::FnDecl;

use super::find_fn;

/// The entry fn's declaration, on its app-owned impl page.
fn entry_fn<'a>(loaded: &'a LoadedProject, app_root: &Path) -> Option<(&'a str, FnDecl<'a>)> {
    let (module, func) = loaded.entry.as_ref()?;
    app_pages(loaded, app_root)
        .into_iter()
        .filter(|f| f.module_name() == Some(module.as_str()))
        .find_map(|f| Some((f.src.as_str(), find_fn(&f.tree, &f.src, func)?)))
}

/// App-owned impl pages, never an expanded entry shell.
fn app_pages<'a>(loaded: &'a LoadedProject, app_root: &Path) -> Vec<&'a LoadedFile> {
    loaded
        .module_files()
        .filter(|f| {
            matches!(f.kind, LoadedKind::Module { is_header: false })
                && f.path.starts_with(app_root)
                && !f.entry_shell
        })
        .collect()
}

/// The **E0763** refusal for the entry fn, or `None` when it declares no
/// parameter (and when the app has no entry fn at all).
pub(crate) fn arity_refusal(loaded: &LoadedProject, app_root: &Path) -> Option<Diagnostic> {
    let (src, decl) = entry_fn(loaded, app_root)?;
    let name = decl.params().next()?.name()?;
    Some(entry_takes_no_arguments(name.text(src), name.span))
}

/// **E0614** and **E0608**, from the resolution pass (`crate::load`). `tests`
/// says the closure builds a test binary, whose shell calls no entry.
///
/// E0614: no `main` key, no `Main::main`, and a `fn main` in another module.
/// The bootstrap used to take the first such fn in file order; the entry is
/// named now, and a fn that looks like one but is not is refused rather than
/// silently never run.
///
/// E0608: an app that declares instances boots through `BootEntry.ck`, which
/// CALLS the entry (ruling #34). A call across a module boundary reaches only
/// what the callee's header declares, so the entry must be exported. Checked
/// rather than synthesized: a header the compiler wrote would be public API
/// the author never declared.
pub(crate) fn entry_refusals(
    loaded: &LoadedProject,
    app_root: &Path,
    tests: bool,
) -> Option<Diagnostic> {
    let Some((_, decl)) = entry_fn(loaded, app_root) else {
        let config =
            crate::config::ProjectConfig::read(loaded, app_root, crate::config::DEFAULT_ENV);
        if config.entry("main").is_some() || loaded.entry.is_some() {
            return None; // a named, missing fn is E0610's.
        }
        let (module, span) = app_pages(loaded, app_root).into_iter().find_map(|f| {
            let name = find_fn(&f.tree, &f.src, "main")?.name()?.span;
            Some((f.module_name()?, name))
        })?;
        return Some(not_the_entry(module, span));
    };
    let (module, func) = loaded.entry.as_ref()?;
    if tests || loaded.roster.is_empty() {
        return None; // no boot phase, so nothing calls the entry.
    }
    let exported = loaded.module_files().any(|f| {
        matches!(f.kind, LoadedKind::Module { is_header: true })
            && f.module_name() == Some(module.as_str())
            && find_fn(&f.tree, &f.src, func).is_some()
    });
    let span = decl.name()?.span;
    (!exported).then(|| entry_not_exported(module, func, span))
}

/// **E0763** — the entry declares a parameter the entry ABI cannot supply.
fn entry_takes_no_arguments(param: &str, primary: Span) -> Diagnostic {
    Diagnostic::error(
        "E0763",
        format!(
            "this fn is the program's entry, and the entry is called with no arguments \
             (`crt/ck_start.s`: `ck_entry() -> i64`), so nothing in the image can ever \
             write `{param}` — the declared frame claims a word no caller supplies. \
             Take the parameter off, and read the program's input through \
             `Floor::read_bytes` over a region the compiler carved"
        ),
        primary,
    )
}

/// **E0614** — a `fn main` outside `mod Main`, and no `main` key naming it.
fn not_the_entry(module: &str, span: Span) -> Diagnostic {
    Diagnostic::error(
        "E0614",
        format!(
            "this `fn main` is not the program's entry: the entry is the fn `config`'s `main` \
             key names, and without the key it is `Main::main`, which this app does not \
             declare. Name this one in `project.ck`:\n\n    config {{\n      main: \
             {module}::main,\n    }}\n\nOr move it to `mod Main`"
        ),
        span,
    )
}

/// **E0608** — the entry is not exported, but the boot must call it.
fn entry_not_exported(module: &str, func: &str, span: Span) -> Diagnostic {
    Diagnostic::error(
        "E0608",
        format!(
            "`instances` declares instances, so this app boots through the entry shell, and \
             the shell CALLS `{module}::{func}` instead of being replaced by it (owner ruling \
             #34: entry is an entry, not a topology class). A call across a module boundary \
             reaches only what the callee's header declares, so the entry is public surface \
             now. Declare it in `{module}.ckh`:\n\n    mod {module}\n\n    fn {func}() -> …\n\n\
             Or declare no instances, and this app keeps its entry outright"
        ),
        span,
    )
}
