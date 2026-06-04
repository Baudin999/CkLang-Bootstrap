//! Loading a single `.ck` file into a usable symbol table for the REPL.
//!
//! Runs the full front-end the runtime has today: lex, parse, effect
//! uniqueness, link, header/impl matching, body resolution (incl. qualified
//! paths). Any diagnostic blocks loading — the REPL refuses to start against a
//! file that does not cleanly produce a resolved module. HIR body lowering
//! (N6) is *not* run yet: order 2's evaluator will consume it, and rerunning
//! it here ahead of that consumer would land unused HIR on disk every load.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use ck_diag::{Diagnostic, render as render_diag};
use ck_hir::{Interner, ModuleId};
use ck_load::{DiskFs, LoadedKind, LoadedProject, load_project};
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

/// The outcome of running the single-file front-end over a `.ck` source:
/// either a fully [`LoadedProgram`], or the structured diagnostics that blocked
/// it — *retained, not rendered*, so a caller can reconcile them (the corpus
/// `trap.md` harness) instead of only seeing a rendered string. The large
/// loaded variant is boxed to keep the enum small.
pub(crate) enum FrontEnd {
    Loaded(Box<LoadedProgram>),
    /// `src` is kept beside the diagnostics so spans can be lowered to
    /// `(line, col)` without re-reading the file.
    Diagnostics {
        path: String,
        src: String,
        diagnostics: Vec<Diagnostic>,
    },
}

/// Read, lex, parse, link, and body-resolve `path`. Any lexer / parser / linker
/// / effect / body-resolution diagnostic yields [`FrontEnd::Diagnostics`]
/// rather than a built program; a clean run yields [`FrontEnd::Loaded`]. The
/// `Err` channel carries only the non-diagnostic failures (unreadable file, no
/// module declaration) that have no span to reconcile.
pub(crate) fn front_end(path: &Path) -> Result<FrontEnd, String> {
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
        return Ok(FrontEnd::Diagnostics {
            path: path_str,
            src,
            diagnostics: diags,
        });
    }

    let module_id =
        file_module_id.ok_or_else(|| format!("ck: no module declaration in `{path_str}`"))?;
    let resolved =
        resolved_for_file.ok_or_else(|| format!("ck: no resolved module for `{path_str}`"))?;
    let module_name = interner
        .resolve(interner.module_data(module_id).name)
        .to_owned();
    Ok(FrontEnd::Loaded(Box::new(LoadedProgram {
        interner,
        modules: linked.modules,
        module_id,
        module_name,
        path: path_str,
        tree: parse_out.tree,
        src,
        resolved,
        builtin_assert: effects.builtin_assert,
    })))
}

/// Read, lex, parse, link, and body-resolve `path` into a [`LoadedProgram`].
/// Any lexer / parser / linker / effect / body-resolution diagnostic blocks
/// loading and is returned rendered. The structured-diagnostic sibling is
/// [`front_end`].
pub(crate) fn load_program(path: &Path) -> Result<LoadedProgram, String> {
    match front_end(path)? {
        FrontEnd::Loaded(program) => Ok(*program),
        FrontEnd::Diagnostics {
            path, diagnostics, ..
        } => Err(render_all(&diagnostics, &path)),
    }
}

/// One source file's structured diagnostics, paired with the text its spans
/// index into. The closure sibling of the `(src, Vec<Diagnostic>)` pair
/// [`front_end`] yields for a single file — but here each file of a whole
/// project *closure* carries its own, attributed by [`FileId`] (the corpus
/// `trap.md` harness reconciles per file, not per build).
pub(crate) struct FileDiagnostics {
    /// The source path the diagnostics' spans index into.
    pub(crate) path: PathBuf,
    /// That file's full source text (for lowering spans to `(line, col)`).
    pub(crate) src: String,
    /// Every front-end diagnostic whose span falls in this file.
    pub(crate) diagnostics: Vec<Diagnostic>,
}

/// Run the whole front-end over the project closure rooted at `app_root`, with
/// the `stdlib_root` unit injected (**L6**), and return the diagnostics for
/// every **app-owned** module file, attributed to that file.
///
/// This is the closure form of [`front_end`]: rather than resolving one `.ck`
/// in isolation (where every cross-module floor ref and every `.ckh`-declared
/// type is an undeclared name), it loads the unit through [`load_project`] and
/// runs N2 effects + link + N3 bodies over the merged closure — exactly the
/// pipeline `ck_cktest`'s `load_link_resolve` proves end-to-end. Files belonging
/// to the injected stdlib (or any dependency) are linked so the app's refs
/// resolve, but their *own* diagnostics are not returned: each unit reconciles
/// against its own `trap.md`. When `app_root == stdlib_root` the stdlib **is**
/// the app under test, so its files are the app-owned ones.
///
/// Body resolution runs only for app-owned impl modules; link / effect / loader
/// diagnostics are kept when their span lands in an app-owned file. The result
/// is sorted by path for a deterministic sweep.
pub(crate) fn closure_diagnostics(app_root: &Path, stdlib_root: &Path) -> Vec<FileDiagnostics> {
    let fs = DiskFs::new();
    let loaded = load_project(&fs, app_root, Some(stdlib_root));
    let mut interner = Interner::new();

    // N2 + link run over the *whole* closure: that is what lets an app-owned
    // ref bind to a stdlib (or dependency) symbol in the first place.
    let effects = collect_project_effects(
        loaded.module_files().map(|f| ModuleSource {
            tree: &f.tree,
            src: &f.src,
        }),
        &mut interner,
    );
    let linked = link_project(
        loaded.module_files().map(|f| ModuleFile {
            tree: &f.tree,
            src: &f.src,
            role: match f.kind {
                LoadedKind::Module { is_header: true } => FileRole::Header,
                // Impl modules and (never-yielded) manifests both link as Impl;
                // `module_files()` excludes manifests, so this only sees `.ck`.
                _ => FileRole::Impl,
            },
        }),
        &mut interner,
    );

    let mut diags: Vec<Diagnostic> = Vec::new();
    diags.extend(loaded.diagnostics.iter().cloned());
    diags.extend(effects.diagnostics.iter().cloned());
    diags.extend(linked.diagnostics.iter().cloned());
    diags.extend(app_parse_diagnostics(&loaded, app_root));
    diags.extend(resolve_app_bodies(
        &loaded,
        app_root,
        &linked,
        &effects.table,
        &mut interner,
    ));
    group_app_diagnostics(&loaded, app_root, diags)
}

/// Re-derive parse diagnostics for each **app-owned** module file under its own
/// [`FileId`]. The loader keeps each file's parsed *tree* but discards its parse
/// diagnostics (its contract is the structural L1/L2 checks only — `loader.rs`),
/// so without this the lexer/parser diagnostics (E0036 statement-`match`, E0048,
/// …) the single-file [`front_end`] surfaced would silently vanish from the
/// closure reconcile.
fn app_parse_diagnostics(loaded: &LoadedProject, app_root: &Path) -> Vec<Diagnostic> {
    loaded
        .module_files()
        .filter(|f| f.path.starts_with(app_root))
        .flat_map(|f| ck_parser::parse(f.file, ck_lex::lex(f.file, &f.src)).diagnostics)
        .collect()
}

/// Run N3 body resolution for the **app-owned impl** modules against the linked
/// closure, returning their diagnostics. The injected stdlib's (or a dep's) own
/// bodies are *not* resolved here: they reconcile against their own `trap.md`,
/// so emitting their diagnostics into this app's reconcile would be wrong.
fn resolve_app_bodies(
    loaded: &LoadedProject,
    app_root: &Path,
    linked: &ck_resolve::LinkedProject,
    effects: &ck_resolve::ProjectEffectTable,
    interner: &mut Interner,
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    for f in loaded.module_files() {
        let is_impl = matches!(f.kind, LoadedKind::Module { is_header: false });
        if !is_impl || !f.path.starts_with(app_root) {
            continue;
        }
        let Some(name) = f.module_name() else {
            continue;
        };
        let Some(id) = linked.modules.module(interner.intern(name)) else {
            continue;
        };
        let Some(scope) = linked.modules.scope(id) else {
            continue;
        };
        let resolved =
            resolve_module_bodies(&f.tree, &f.src, scope, &linked.modules, effects, interner);
        diags.extend(resolved.diagnostics);
    }
    diags
}

/// Attribute each diagnostic to its source file via the span's [`FileId`], keep
/// only those landing in an app-owned file, and group by path (the corpus
/// harness reconciles per file). A file with no diagnostics is omitted.
fn group_app_diagnostics(
    loaded: &LoadedProject,
    app_root: &Path,
    diags: Vec<Diagnostic>,
) -> Vec<FileDiagnostics> {
    let mut by_file: BTreeMap<PathBuf, Vec<Diagnostic>> = BTreeMap::new();
    for diag in diags {
        let Some(path) = loaded.path_of(diag.span.file) else {
            continue;
        };
        if !path.starts_with(app_root) {
            continue;
        }
        by_file.entry(path.to_path_buf()).or_default().push(diag);
    }
    by_file
        .into_iter()
        .map(|(path, diagnostics)| {
            let src = loaded
                .files
                .iter()
                .find(|f| f.path == path)
                .map(|f| f.src.clone())
                .unwrap_or_default();
            FileDiagnostics {
                path,
                src,
                diagnostics,
            }
        })
        .collect()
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
