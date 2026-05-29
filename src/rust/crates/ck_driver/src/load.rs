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
    BuiltinAssert, FileRole, ModuleFile, ModuleSource, ProjectModuleTable, ResolvedModule,
    collect_project_effects, link_project, resolve_module_bodies,
};
use ck_span::FileId;
use ck_syntax::SyntaxNode;

/// A `.ck` file's resolved module, ready for `spawn` and `run` lookups.
///
/// The interner is the one used to allocate every handle in the table, so
/// further symbol lookups against `modules` must intern through this same
/// interner. The REPL holds this whole bundle as a single owned unit; the
/// parse tree + resolved bodies + source text are retained so order 2's
/// evaluator can lower a `test fn` body on demand without re-running the
/// front-end.
#[derive(Debug)]
pub(crate) struct LoadedProgram {
    pub(crate) interner: Interner,
    pub(crate) modules: ProjectModuleTable,
    pub(crate) module_id: ModuleId,
    pub(crate) module_name: String,
    pub(crate) path: String,
    /// The owned parse tree. Lowering needs to walk it to find each fn's body
    /// node, so we keep it around for the lifetime of the loaded program.
    pub(crate) tree: SyntaxNode,
    /// Original source text. Literal values are recovered from spans into this
    /// (`ck_eval` reads it directly).
    pub(crate) src: String,
    /// Per-body resolution, including the `FnId → body-index` map the
    /// evaluator uses to find the resolved body for a `test fn`.
    pub(crate) resolved: ResolvedModule,
    /// Handles for the ambient `Assert` built-in; the evaluator uses these to
    /// recognize `Assert::*` call sites.
    pub(crate) builtin_assert: BuiltinAssert,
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
    let (file_module_id, resolved_for_file, body_diagnostics) = resolve_file_bodies(
        &parse_out.tree,
        &src,
        &linked,
        &effects.table,
        &mut interner,
    );

    let mut diags = parse_out.diagnostics;
    diags.extend(effects.diagnostics);
    diags.extend(linked.diagnostics);
    diags.extend(body_diagnostics);
    if !diags.is_empty() {
        return Err(render_all(&diags, &path_str));
    }

    let module_id =
        file_module_id.ok_or_else(|| format!("ck: no module declaration in `{path_str}`"))?;
    let resolved =
        resolved_for_file.ok_or_else(|| format!("ck: no resolved module for `{path_str}`"))?;
    let module_name = interner
        .resolve(interner.module_data(module_id).name)
        .to_owned();
    Ok(LoadedProgram {
        interner,
        modules: linked.modules,
        module_id,
        module_name,
        path: path_str,
        tree: parse_out.tree,
        src,
        resolved,
        builtin_assert: effects.builtin_assert,
    })
}

/// Resolve every body in the file's single module, keeping the `ResolvedModule`
/// for the evaluator and surfacing the diagnostics for the loader's gate. A
/// single file holds exactly one module — the loop produces at most one
/// `ResolvedModule`. Pulled out of [`load_program`] to keep it under the
/// architectural R4 function-LoC cap.
fn resolve_file_bodies(
    tree: &SyntaxNode,
    src: &str,
    linked: &ck_resolve::LinkedProject,
    effects: &ck_resolve::ProjectEffectTable,
    interner: &mut Interner,
) -> (Option<ModuleId>, Option<ResolvedModule>, Vec<Diagnostic>) {
    let mut body_diagnostics: Vec<Diagnostic> = Vec::new();
    let mut file_module_id: Option<ModuleId> = None;
    let mut resolved_for_file: Option<ResolvedModule> = None;
    for &module_id in &linked.file_modules {
        if let Some(scope) = linked.modules.scope(module_id) {
            let resolved =
                resolve_module_bodies(tree, src, scope, &linked.modules, effects, interner);
            body_diagnostics.extend(resolved.diagnostics.clone());
            file_module_id = Some(module_id);
            resolved_for_file = Some(resolved);
        }
    }
    (file_module_id, resolved_for_file, body_diagnostics)
}

fn render_all(diags: &[Diagnostic], path: &str) -> String {
    let mut out = String::new();
    for diag in diags {
        out.push_str(&render_diag(diag, path));
    }
    out
}
