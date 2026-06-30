//! Source → object bytes for `ck run` — the front-end + F1/F2 compile path.
//!
//! `ck run <file>.ck` needs a real binary; this module produces the object bytes
//! for the file's `main` function by *driving* the existing stages end-to-end:
//! the single-file front-end (lex / parse / effects / link / resolve), then the
//! type-check cascade (`ck_types`' signature lift + coherence / trait / field /
//! payload tables + `check_fn_body`), then F1 lowering (`ck_lower::lower_body`)
//! and F2 codegen (`ck_lower::codegen::emit_object`). It *calls* the type checker
//! through its public API — it does not modify it. The driver is the integration
//! point: lowering emits the object, the linker ([`crate::link`]) turns it into a
//! binary, the container ([`crate::container`]) runs it.
//!
//! F2 scope only: the file must declare a `main` whose body is in the literal /
//! arithmetic subset the Cranelift backend supports; anything else surfaces as a
//! codegen error. Wider language coverage rides the R-cascade, not F3.

use std::path::Path;

use ck_diag::{Diagnostic, render as render_diag};
use ck_hir::{Interner, ItemRef, ModuleId};
use ck_load::LoadedProject;
use ck_resolve::{
    FileRole, LinkedProject, ModuleFile, ModuleSource, ProjectEffectTable, ResolvedModule,
    collect_project_effects, link_project, lower_body, resolve_module_bodies,
};
use ck_span::FileId;
use ck_syntax::{DeclHead, SyntaxNode, child_nodes};
use ck_types::{
    FieldTypeTable, ParsedModule, PayloadTypeTable, ProjectCoherenceTable, SignatureTable,
    TraitMethodTable, build_coherence_table, build_field_types, build_payload_types,
    build_trait_methods, check_field_rules, check_fn_body, lift_signatures,
};

/// A failure to compile a `.ck` file to object bytes.
#[derive(Debug)]
pub enum CompileError {
    /// The file could not be read, or the front-end / type-check cascade raised
    /// diagnostics. Carries a rendered, ready-to-print message.
    FrontEnd(String),
    /// The file resolved cleanly but declares no `main` function to run.
    NoMain(String),
    /// `main`'s body is outside the F2 Cranelift subset (or another codegen
    /// failure). Carries the backend's message.
    Codegen(String),
}

impl std::fmt::Display for CompileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::FrontEnd(m) | Self::NoMain(m) | Self::Codegen(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for CompileError {}

/// The project-global type-check tables `check_fn_body` consults, owned together
/// so they outlive the per-fn borrow of the interner.
struct Tables {
    signatures: SignatureTable,
    coherence: ProjectCoherenceTable,
    trait_methods: TraitMethodTable,
    field_types: FieldTypeTable,
    payload_types: PayloadTypeTable,
}

/// Compile the `main` function of `path` to a Cranelift object's bytes.
///
/// # Errors
/// [`CompileError::FrontEnd`] for an unreadable file or any front-end /
/// type-check diagnostic; [`CompileError::NoMain`] if no `main` is declared;
/// [`CompileError::Codegen`] if `main`'s body is outside the F2 subset.
pub fn compile_main_object(path: &Path) -> Result<Vec<u8>, CompileError> {
    let path_str = path.display().to_string();
    let src = std::fs::read_to_string(path)
        .map_err(|e| CompileError::FrontEnd(format!("ck: failed to read `{path_str}`: {e}")))?;

    let file = FileId(0);
    let parse_out = ck_parser::parse(file, ck_lex::lex(file, &src));
    let mut interner = Interner::new();
    let effects = collect_project_effects(
        std::iter::once(ModuleSource {
            tree: &parse_out.tree,
            src: &src,
        }),
        &mut interner,
    );
    let linked = link_project(
        std::iter::once(ModuleFile {
            tree: &parse_out.tree,
            src: &src,
            role: FileRole::Impl,
        }),
        &mut interner,
    );
    let module = *linked.file_modules.first().ok_or_else(|| {
        CompileError::FrontEnd(format!("ck: no module declaration in `{path_str}`"))
    })?;
    let resolved = resolve_one(
        &parse_out.tree,
        &src,
        module,
        &linked,
        &effects.table,
        &mut interner,
    );

    let mut diags = parse_out.diagnostics;
    diags.extend(effects.diagnostics);
    diags.extend(linked.diagnostics.iter().cloned());
    diags.extend(resolved.diagnostics.iter().cloned());

    let tables = build_tables(
        &parse_out.tree,
        &src,
        module,
        &linked,
        &mut interner,
        &mut diags,
    );
    if !diags.is_empty() {
        return Err(CompileError::FrontEnd(render_all(&diags, &path_str)));
    }
    // An actor binary auto-spawns its declared actor at boot (order-5a): no
    // `fn main`, no user body lowered here — the synthesized entry runs the
    // single-actor lifecycle. A `fn main` file keeps the F1/F2 literal path.
    if let Some(actor_name) = first_actor_name(&parse_out.tree, &src) {
        return ck_lower::codegen::emit_actor_object(&actor_name)
            .map_err(|e| CompileError::Codegen(format!("ck: codegen failed: {e}")));
    }
    emit_main(
        &parse_out.tree,
        &src,
        module,
        &linked,
        &resolved,
        &tables,
        &mut interner,
    )
}

/// Compile a multi-module **project closure** rooted at `app_root` (app +
/// injected `stdlib_root`, **L6**) to the entry actor's object bytes.
///
/// Where [`compile_main_object`] resolves one `.ck` in isolation, this routes
/// the run path through the same closure cascade the corpus `trap.md` harness
/// uses ([`crate::load::closure_load`]): `ck_load::load_project` → N2 effects +
/// link + N3 bodies over the merged closure, so cross-module refs (a stdlib
/// `Log` effect, a sibling module's surface) bind. A clean closure then emits
/// the app's entry `actor` via the order-5a [`emit_actor_object`] path — the
/// boot supervisor spawns it with a trivial behavior. The spawn body is **not**
/// executed (behavior execution + effect dispatch are later slices), so a
/// program that logs still prints nothing here.
///
/// [`emit_actor_object`]: ck_lower::codegen::emit_actor_object
///
/// # Errors
/// [`CompileError::FrontEnd`] if any app-owned module raises a front-end
/// diagnostic; [`CompileError::NoMain`] if no app module declares an `actor`;
/// [`CompileError::Codegen`] if the actor entry fails to assemble.
pub fn compile_project_object(
    app_root: &Path,
    stdlib_root: &Path,
) -> Result<Vec<u8>, CompileError> {
    let crate::load::ClosureLoad {
        loaded,
        diagnostics,
    } = crate::load::closure_load(app_root, stdlib_root);
    if let Some(rendered) = render_closure_diagnostics(&diagnostics) {
        return Err(CompileError::FrontEnd(rendered));
    }
    let actor = first_app_actor(&loaded, app_root).ok_or_else(|| {
        CompileError::NoMain(format!(
            "ck: no `actor` declared in the app at `{}` to run",
            app_root.display()
        ))
    })?;
    ck_lower::codegen::emit_actor_object(&actor)
        .map_err(|e| CompileError::Codegen(format!("ck: codegen failed: {e}")))
}

/// Render every app-owned closure diagnostic against its own source path, or
/// `None` if the closure is clean. Each file's spans index its own text, so the
/// path is the render key per file (not one shared file name).
fn render_closure_diagnostics(files: &[crate::load::FileDiagnostics]) -> Option<String> {
    let mut out = String::new();
    for file in files {
        let path = file.path.display().to_string();
        for diag in &file.diagnostics {
            out.push_str(&render_diag(diag, &path));
        }
    }
    (!out.is_empty()).then_some(out)
}

/// The first `actor` declared in an **app-owned** module of the loaded closure
/// (the injected stdlib's own modules are skipped — the entry is the app's).
/// Files iterate in `FileId` order, so this is deterministic.
fn first_app_actor(loaded: &LoadedProject, app_root: &Path) -> Option<String> {
    loaded
        .module_files()
        .filter(|f| f.path.starts_with(app_root))
        .find_map(|f| first_actor_name(&f.tree, &f.src))
}

/// Resolve the single module's bodies against its merged scope.
fn resolve_one(
    tree: &SyntaxNode,
    src: &str,
    module: ModuleId,
    linked: &LinkedProject,
    effects: &ProjectEffectTable,
    interner: &mut Interner,
) -> ResolvedModule {
    let scope = linked
        .modules
        .scope(module)
        .expect("linked module has a scope");
    resolve_module_bodies(tree, src, scope, &linked.modules, effects, interner)
}

/// Build the five project-global type-check tables, folding the coherence /
/// trait / field-rule diagnostics into `diags` (the per-fn payload table raises
/// none of its own). A single-module project, so each builder sees one page.
fn build_tables(
    tree: &SyntaxNode,
    src: &str,
    module: ModuleId,
    linked: &LinkedProject,
    interner: &mut Interner,
    diags: &mut Vec<Diagnostic>,
) -> Tables {
    let page = || ParsedModule { tree, src, module };
    let signatures = lift_signatures(std::iter::once(page()), &linked.modules, interner);
    let (coherence, coherence_diags) =
        build_coherence_table(std::iter::once(page()), &linked.modules, interner);
    diags.extend(coherence_diags);
    let (trait_methods, trait_diags) =
        build_trait_methods(std::iter::once(page()), &linked.modules, interner);
    diags.extend(trait_diags);
    let field_types = build_field_types(std::iter::once(page()), &linked.modules, interner);
    diags.extend(check_field_rules(
        std::iter::once(page()),
        &linked.modules,
        &coherence,
        &field_types,
        interner,
    ));
    let payload_types = build_payload_types(std::iter::once(page()), &linked.modules, interner);
    Tables {
        signatures,
        coherence,
        trait_methods,
        field_types,
        payload_types,
    }
}

/// The first `actor` declaration's name in source order, if the module declares
/// one. An actor binary auto-spawns this actor at boot (order-5a) instead of
/// running a `fn main`; name uniqueness is already enforced by name resolution.
fn first_actor_name(tree: &SyntaxNode, src: &str) -> Option<String> {
    child_nodes(tree)
        .filter_map(DeclHead::from_node)
        .find_map(|d| match d {
            DeclHead::Actor(a) => a.name().map(|n| n.text(src).to_owned()),
            _ => None,
        })
}

/// Find `main`, type-check it, and lower → emit its object bytes.
fn emit_main(
    tree: &SyntaxNode,
    src: &str,
    module: ModuleId,
    linked: &LinkedProject,
    resolved: &ResolvedModule,
    tables: &Tables,
    interner: &mut Interner,
) -> Result<Vec<u8>, CompileError> {
    let scope = linked.modules.scope(module).expect("module scope");
    let main_sym = interner.intern("main");
    let fn_decl = child_nodes(tree)
        .filter_map(DeclHead::from_node)
        .find_map(|d| match d {
            DeclHead::Fn(f) if f.name().is_some_and(|n| n.text(src) == "main") => Some(f),
            _ => None,
        })
        .ok_or_else(|| CompileError::NoMain("ck: no `main` function to run".to_owned()))?;

    let Some(entry) = scope.lookup(main_sym) else {
        return Err(CompileError::NoMain(
            "ck: no `main` function to run".to_owned(),
        ));
    };
    let ItemRef::Fn(fn_id) = entry.item else {
        return Err(CompileError::NoMain(
            "ck: `main` is not a function".to_owned(),
        ));
    };
    let body_idx = *resolved
        .bodies_by_fn
        .get(&fn_id)
        .ok_or_else(|| CompileError::NoMain("ck: `main` has no resolved body".to_owned()))?;
    let resolved_body = &resolved.bodies[body_idx];
    let body_node = fn_decl
        .body()
        .ok_or_else(|| CompileError::NoMain("ck: `main` has no body".to_owned()))?;

    let body = lower_body(body_node, resolved_body, src, interner);
    let signature = tables
        .signatures
        .fn_signature(fn_id)
        .expect("lifted signature for resolved `main`")
        .clone();
    let mut typeck_diags = Vec::new();
    let types = check_fn_body(
        fn_decl,
        &body,
        resolved_body,
        &signature,
        &tables.signatures,
        &tables.coherence,
        &tables.trait_methods,
        &tables.field_types,
        &tables.payload_types,
        src,
        scope,
        interner,
        &mut typeck_diags,
    );
    if !typeck_diags.is_empty() {
        return Err(CompileError::FrontEnd(render_all(&typeck_diags, "main.ck")));
    }
    let floor = ck_lower::lower_body(&body, &types);
    ck_lower::codegen::emit_object(&floor, src)
        .map_err(|e| CompileError::Codegen(format!("ck: codegen failed: {e}")))
}

fn render_all(diags: &[Diagnostic], path: &str) -> String {
    let mut out = String::new();
    for diag in diags {
        out.push_str(&render_diag(diag, path));
    }
    out
}
