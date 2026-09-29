//! The single-file front end's body resolution, split from `load.rs` for the
//! R3 file-LoC cap.

use ck_diag::Diagnostic;
use ck_hir::{Interner, ModuleId};
use ck_resolve::resolve_module_bodies;
use ck_syntax::SyntaxNode;

/// Resolve every body in the file's single module, surfacing the diagnostics
/// for the loader's gate and reporting which module the file declared. A single
/// file holds exactly one module — the loop visits at most one. The resolved
/// bodies are not retained: nothing consumes them yet (execution is the codegen
/// path, not yet landed), so only their diagnostics escape. Pulled out of
/// [`load_program`] to keep it under the architectural R4 function-LoC cap.
pub(super) fn resolve_file_bodies(
    tree: &SyntaxNode,
    src: &str,
    linked: &ck_resolve::LinkedProject,
    effects: &ck_resolve::ProjectEffectTable,
    interner: &mut Interner,
) -> (Option<ModuleId>, Vec<Diagnostic>) {
    let mut body_diagnostics: Vec<Diagnostic> = Vec::new();
    let mut file_module_id: Option<ModuleId> = None;
    for &module_id in &linked.file_modules {
        if let Some(scope) = linked.modules.scope(module_id) {
            let resolved =
                resolve_module_bodies(tree, src, scope, &linked.modules, effects, interner);
            body_diagnostics.extend(resolved.diagnostics);
            file_module_id = Some(module_id);
        }
    }
    (file_module_id, body_diagnostics)
}
