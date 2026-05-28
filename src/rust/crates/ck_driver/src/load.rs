//! Loading a single `.ck` file into a usable symbol table for the REPL.
//!
//! The REPL needs only the per-module top-level scope — enough to resolve
//! `spawn <Name>` against the module's actor decls (slice N8). Body resolution
//! and lowering belong to later runtime orders and stay off this path.

use std::path::Path;

use ck_diag::{Diagnostic, render as render_diag};
use ck_hir::{Interner, ModuleScope};
use ck_span::FileId;

/// A `.ck` file's top-level symbol table, loaded and ready for `spawn` lookups.
///
/// The interner is the one used to allocate every handle the [`ModuleScope`]
/// refers to, so further lookups against that scope must intern through this
/// same interner. The REPL holds the pair as a single owned unit.
pub(crate) struct LoadedProgram {
    pub(crate) interner: Interner,
    pub(crate) scope: ModuleScope,
    pub(crate) module_name: String,
    pub(crate) path: String,
}

/// Read, lex, parse, and collect `path` into a [`LoadedProgram`]. Any lexer /
/// parser / collector diagnostic blocks loading — the REPL refuses to start
/// against a file that does not cleanly produce a symbol table.
pub(crate) fn load_program(path: &Path) -> Result<LoadedProgram, String> {
    let path_str = path.display().to_string();
    let src = std::fs::read_to_string(path)
        .map_err(|e| format!("ck: failed to read `{path_str}`: {e}"))?;

    let lex_out = ck_lex::lex(FileId(0), &src);
    let parse_out = ck_parser::parse(FileId(0), lex_out);
    let mut interner = Interner::new();
    let collected = ck_resolve::collect_module(&parse_out.tree, &src, &mut interner);

    let mut diags = parse_out.diagnostics;
    diags.extend(collected.diagnostics);
    if !diags.is_empty() {
        return Err(render_all(&diags, &path_str));
    }

    let module_id = collected.scope.module();
    let module_name = interner
        .resolve(interner.module_data(module_id).name)
        .to_owned();
    Ok(LoadedProgram {
        interner,
        scope: collected.scope,
        module_name,
        path: path_str,
    })
}

fn render_all(diags: &[Diagnostic], path: &str) -> String {
    let mut out = String::new();
    for diag in diags {
        out.push_str(&render_diag(diag, path));
    }
    out
}
