//! **E0763** — the entry ABI takes no arguments.
//!
//! `crt/ck_start.s` is the whole contract between the image and the program:
//! `call ck_entry # ck_entry() -> i64 exit code in %rax`. The entry is called
//! with an EMPTY argument list, so a parameter of `fn main` names a value that
//! has no producer anywhere in the image — the declared frame claims one word
//! the caller never writes, which is Law 4 (exactness, both directions) failing
//! in the "declared > actual" direction.
//!
//! The refusal itself was never in doubt; WHERE it was refused was the defect.
//! Before this pass `ckc check` reported such a program CLEAN and codegen then
//! died with `unsupported Floor IR form` against the span of the parameter's
//! USE — a diagnostic naming an IR form the author never wrote, in a stage the
//! author cannot reason about. Anchoring the refusal at the parameter's own
//! name puts it back on the author's text
//! (`tests/capability/fn_main_declares_a_parameter.cktest`).
//!
//! **Not gated on the entry asked.** `ckc test` never calls an app's `fn main`,
//! but that makes the parameter unreachable rather than supplied — one law, no
//! test carve-out, the same reading `crate::door` takes of ruling #41.
//!
//! Run from [`super::typecheck::run_type_cascade`], the one pass both `ckc run`
//! and `ckc check` share, so the two commands cannot disagree about a program
//! the way they did before.

use std::path::Path;

use ck_diag::Diagnostic;
use ck_load::{LoadedKind, LoadedProject};
use ck_span::Span;
use ck_syntax::{DeclHead, SyntaxNode, child_nodes};

/// The **E0763** refusal for the app's own `fn main`, or `None` when it declares
/// no parameter (and when the app has no free `fn main` at all).
///
/// App-owned impl pages only, and never an expanded entry shell — the mirror of
/// `ck_load`'s `Ctx::app_entry`, which decides an app's entry SHAPE off exactly
/// this file set. A `.ckh` cannot carry the fault: a header declares the
/// signature the impl must match, and the impl is what is scanned here.
pub(crate) fn arity_refusal(loaded: &LoadedProject, app_root: &Path) -> Option<Diagnostic> {
    loaded
        .module_files()
        .filter(|f| {
            matches!(f.kind, LoadedKind::Module { is_header: false })
                && f.path.starts_with(app_root)
                && !f.entry_shell
        })
        .find_map(|f| first_entry_param(&f.tree, &f.src))
        .map(|(name, span)| entry_takes_no_arguments(&name, span))
}

/// The name and span of the FIRST parameter of a top-level `fn main` in `tree`.
/// `None` when the page declares no `fn main`, or declares one taking nothing.
fn first_entry_param(tree: &SyntaxNode, src: &str) -> Option<(String, Span)> {
    child_nodes(tree).find_map(|n| match DeclHead::from_node(n) {
        Some(DeclHead::Fn(f)) if f.name().is_some_and(|t| t.text(src) == "main") => {
            let name = f.params().next()?.name()?;
            Some((name.text(src).to_owned(), name.span))
        }
        _ => None,
    })
}

/// **E0763** — `fn main` declares a parameter the entry ABI cannot supply.
fn entry_takes_no_arguments(param: &str, primary: Span) -> Diagnostic {
    Diagnostic::error(
        "E0763",
        format!(
            "`fn main` is the program's entry, and the entry is called with no arguments \
             (`crt/ck_start.s`: `ck_entry() -> i64`), so nothing in the image can ever \
             write `{param}` — the declared frame claims a word no caller supplies. \
             Take the parameter off, and read the program's input through \
             `Floor::read_bytes` over a region the compiler carved"
        ),
        primary,
    )
}
