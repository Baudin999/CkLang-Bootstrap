//! Loading a single `.ck` file into a usable symbol table for the REPL.
//!
//! Runs the full front-end the runtime has today: lex, parse, effect
//! uniqueness, link, header/impl matching, body resolution (incl. qualified
//! paths). Any diagnostic blocks loading — the REPL refuses to start against a
//! file that does not cleanly produce a resolved module. HIR body lowering
//! (N6) is *not* run yet: order 2's evaluator will consume it, and rerunning
//! it here ahead of that consumer would land unused HIR on disk every load.

use std::path::Path;

use ck_diag::{Diagnostic, render as render_diag};
use ck_hir::{Interner, ModuleId};
use ck_resolve::{
    FileRole, ModuleFile, ModuleSource, ProjectModuleTable, collect_project_effects,
    link_project, resolve_module_bodies,
};
use ck_span::FileId;

/// A `.ck` file's resolved module, ready for `spawn` lookups.
///
/// The interner is the one used to allocate every handle in the table, so
/// further symbol lookups against `modules` must intern through this same
/// interner. The REPL holds the trio (interner + table + this file's module
/// id) as a single owned unit.
#[derive(Debug)]
pub(crate) struct LoadedProgram {
    pub(crate) interner: Interner,
    pub(crate) modules: ProjectModuleTable,
    pub(crate) module_id: ModuleId,
    pub(crate) module_name: String,
    pub(crate) path: String,
}

/// Read, lex, parse, link, and body-resolve `path` into a [`LoadedProgram`].
/// Any lexer / parser / linker / effect / body-resolution diagnostic blocks
/// loading.
pub(crate) fn load_program(path: &Path) -> Result<LoadedProgram, String> {
    let path_str = path.display().to_string();
    let src = std::fs::read_to_string(path)
        .map_err(|e| format!("ck: failed to read `{path_str}`: {e}"))?;

    let file_id = FileId(0);
    let lex_out = ck_lex::lex(file_id, &src);
    let parse_out = ck_parser::parse(file_id, lex_out);
    let mut interner = Interner::new();

    // N2 — effect uniqueness across the project closure (one module here).
    let effects = collect_project_effects(
        std::iter::once(ModuleSource {
            tree: &parse_out.tree,
            src: &src,
        }),
        &mut interner,
    );

    // L3 + L4 + N5 — link the file, build the project module table, cross-check
    // header/impl. A single `.ck` file is treated as an `Impl` page (no header).
    let role = match path.extension().and_then(|e| e.to_str()) {
        Some("ckh") => FileRole::Header,
        _ => FileRole::Impl,
    };
    let linked = link_project(
        std::iter::once(ModuleFile {
            tree: &parse_out.tree,
            src: &src,
            role,
        }),
        &mut interner,
    );

    // N3 + N4 — body resolution against the merged scope and the linked table,
    // with the effect table in hand for qualified `Effect::op` paths.
    let mut body_diagnostics: Vec<Diagnostic> = Vec::new();
    let mut file_module_id: Option<ModuleId> = None;
    for &module_id in &linked.file_modules {
        if let Some(scope) = linked.modules.scope(module_id) {
            let resolved = resolve_module_bodies(
                &parse_out.tree,
                &src,
                scope,
                &linked.modules,
                &effects.table,
                &mut interner,
            );
            body_diagnostics.extend(resolved.diagnostics);
            file_module_id = Some(module_id);
        }
    }

    let mut diags = parse_out.diagnostics;
    diags.extend(effects.diagnostics);
    diags.extend(linked.diagnostics);
    diags.extend(body_diagnostics);
    if !diags.is_empty() {
        return Err(render_all(&diags, &path_str));
    }

    let module_id = file_module_id
        .ok_or_else(|| format!("ck: no module declaration in `{path_str}`"))?;
    let module_name = interner
        .resolve(interner.module_data(module_id).name)
        .to_owned();
    Ok(LoadedProgram {
        interner,
        modules: linked.modules,
        module_id,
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
