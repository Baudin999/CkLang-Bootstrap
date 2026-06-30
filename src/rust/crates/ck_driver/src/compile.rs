//! Source → object bytes for `ckc run` — the front-end + F1/F2 compile path.
//!
//! `ckc run <file>.ck` needs a real binary; this module produces the object bytes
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
use ck_hir::{Interner, ItemRef, ModuleId, Symbol};
use ck_load::{LoadedFile, LoadedKind, LoadedProject};
use ck_lower::codegen::{ActorBehavior, IntrinsicTargets, OpDispatch};
use ck_lower::floor_ir::{self, ExprKind, Resolution};
use ck_resolve::{
    FileRole, LinkedProject, ModuleFile, ModuleSource, ProjectEffectTable, ProviderEntry,
    ProviderTable, ResolvedModule, collect_project_effects, collect_project_providers,
    link_project, lower_body, resolve_module_bodies,
};
use ck_span::{FileId, Span};
use ck_syntax::{ActorDecl, DeclHead, FnDecl, SyntaxNode, child_nodes};
use ck_types::{
    FieldTypeTable, ParsedModule, PayloadTypeTable, ProjectCoherenceTable, SignatureTable,
    TraitMethodTable, TypeckResults, build_coherence_table, build_field_types, build_payload_types,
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
        .map_err(|e| CompileError::FrontEnd(format!("ckc: failed to read `{path_str}`: {e}")))?;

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
        CompileError::FrontEnd(format!("ckc: no module declaration in `{path_str}`"))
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
    // `fn main`, but its `spawn` body now runs as the actor's behavior between
    // spawn and despawn. A `fn main` file keeps the F1/F2 literal path.
    if let Some(actor) = first_actor_decl(&parse_out.tree) {
        return emit_single_file_actor(actor, &resolved, &src, &mut interner);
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
/// injected `stdlib_root`, **L6**) to the entry's object bytes.
///
/// Where [`compile_main_object`] resolves one `.ck` in isolation, this routes
/// the run path through the same closure cascade the corpus `trap.md` harness
/// uses ([`crate::load::closure_load`]): `ck_load::load_project` → N2 effects +
/// link + N3 bodies over the merged closure, so cross-module refs (a stdlib
/// `Log` effect, a `StdoutLog` provider's surface) bind.
///
/// A clean closure then emits the app's **entry**, choosing by declaration kind:
/// an `actor` is preferred ([`emit_app_actor`], the order-5a path now running the
/// `spawn` body as the actor's behavior), otherwise a `fn main` is resolved,
/// lowered, and emitted via [`emit_app_fn_main`] — the **source-driven stdout**
/// path: a `-> Unit` main whose body calls a floor intrinsic (`StdoutLog::info`)
/// runs that call's native leaf and prints, then exits `0`.
///
/// # Errors
/// [`CompileError::FrontEnd`] if any app-owned module raises a front-end
/// diagnostic; [`CompileError::NoMain`] if no app module declares an `actor` or a
/// `fn main`; [`CompileError::Codegen`] if the entry fails to assemble.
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
    // An `actor` entry wins when present (the order-5a lifecycle path, now running
    // the `spawn` body as the actor's behavior); a `fn main` entry is the
    // source-driven stdout path. Both legal; preferring the actor is unchanged.
    if first_app_actor(&loaded, app_root).is_some() {
        return emit_app_actor(&loaded, app_root);
    }
    emit_app_fn_main(&loaded, app_root)
}

/// The whole-closure analysis the two entry-emit paths share: the cross-module
/// link result, the project effect table, the codegen intrinsic table, and the
/// C2 provider table. Built once over the already-front-end-gated closure (the
/// collectors' diagnostics are dropped here).
struct ClosureAnalysis {
    effects: ProjectEffectTable,
    linked: LinkedProject,
    intrinsics: IntrinsicTargets,
    providers: ProviderTable,
}

/// Run N2 effects + link + the intrinsic and provider collectors over the whole
/// loaded closure, so cross-module refs (a stdlib `Log` effect, a `StdoutLog`
/// provider's surface) bind for whichever entry the app declares.
fn analyze_closure(loaded: &LoadedProject, interner: &mut Interner) -> ClosureAnalysis {
    let effects = collect_project_effects(
        loaded.module_files().map(|f| ModuleSource {
            tree: &f.tree,
            src: &f.src,
        }),
        interner,
    );
    let linked = link_project(
        loaded.module_files().map(|f| ModuleFile {
            tree: &f.tree,
            src: &f.src,
            role: file_role(f),
        }),
        interner,
    );
    let intrinsics = build_intrinsic_targets(loaded, &linked, interner);
    let providers = collect_project_providers(
        loaded.module_files().map(|f| ModuleSource {
            tree: &f.tree,
            src: &f.src,
        }),
        &linked,
        &effects.table,
        interner,
    );
    ClosureAnalysis {
        effects: effects.table,
        linked,
        intrinsics,
        providers: providers.table,
    }
}

/// Re-link the loaded closure, find the app's entry `actor`, resolve its `spawn`
/// body, and emit it via [`emit_actor_entry`] — the order-5a actor path, now
/// lowering the `spawn` body as the actor's behavior (it runs between the
/// `Main`-spawned and `Main`-despawned events). This re-runs the link + body
/// resolution over the already-gated closure to obtain the resolved slot body.
fn emit_app_actor(loaded: &LoadedProject, app_root: &Path) -> Result<Vec<u8>, CompileError> {
    let mut interner = Interner::new();
    let analysis = analyze_closure(loaded, &mut interner);

    for f in loaded.module_files() {
        if !f.path.starts_with(app_root) {
            continue;
        }
        let Some(actor) = first_actor_decl(&f.tree) else {
            continue;
        };
        let name = actor
            .name()
            .map(|n| n.text(&f.src).to_owned())
            .ok_or_else(|| CompileError::Codegen("ckc: actor declaration has no name".to_owned()))?;
        let Some(module_id) = f
            .module_name()
            .and_then(|m| analysis.linked.modules.module(interner.intern(m)))
        else {
            continue;
        };
        let Some(scope) = analysis.linked.modules.scope(module_id) else {
            continue;
        };
        let resolved = resolve_module_bodies(
            &f.tree,
            &f.src,
            scope,
            &analysis.linked.modules,
            &analysis.effects,
            &mut interner,
        );
        let spawn_body = actor.spawn_slots().next().and_then(|s| s.body());
        return emit_actor_entry(
            &name,
            spawn_body,
            &resolved,
            &analysis.intrinsics,
            &analysis.providers,
            &f.src,
            &mut interner,
        );
    }
    Err(CompileError::NoMain(format!(
        "ckc: no `actor` declared in the app at `{}` to run",
        app_root.display()
    )))
}

/// Emit the actor `name`'s object: lower its `spawn` body to a behavior function
/// (run between spawn and despawn), or a trivial null behavior for an empty /
/// absent `spawn`. `resolved` carries the span-keyed resolved slot bodies;
/// `intrinsics` / `providers` resolve the body's calls the same way the `fn main`
/// path does. An empty `spawn {}` lowers to an empty block and stays the order-5a
/// trivial (null-pointer) behavior, so the empty-body actor fixtures keep their
/// exact three-event lifecycle with nothing printed.
fn emit_actor_entry(
    name: &str,
    spawn_body: Option<&SyntaxNode>,
    resolved: &ResolvedModule,
    intrinsics: &IntrinsicTargets,
    providers: &ProviderTable,
    src: &str,
    interner: &mut Interner,
) -> Result<Vec<u8>, CompileError> {
    let lowered =
        spawn_body.and_then(|node| resolved.slot_bodies.get(&node.span).map(|rb| (node, rb)));
    let Some((body_node, resolved_body)) = lowered else {
        return emit_trivial_actor(name);
    };
    let hir = lower_body(body_node, resolved_body, src, interner);
    let floor = ck_lower::lower_body(&hir, &TypeckResults::default());
    if is_empty_block(&floor) {
        return emit_trivial_actor(name);
    }
    // Compile-time DI for the spawn body: bind every interface op it calls
    // (`Log::info` → `Resolution::Op`) to its sole provider `fn`, exactly as the
    // `fn main` path does — a concrete provider call (`StdoutLog::info`) needs no
    // entry. A 0 / 2+ provider count is a resolution error surfaced before codegen.
    let (dispatch, dispatch_diags) = build_op_dispatch(&floor, providers, interner);
    if !dispatch_diags.is_empty() {
        return Err(CompileError::FrontEnd(render_all(&dispatch_diags, name)));
    }
    ck_lower::codegen::emit_actor_object(
        name,
        Some(ActorBehavior {
            body: &floor,
            src,
            intrinsics,
            dispatch: &dispatch,
        }),
    )
    .map_err(|e| CompileError::Codegen(format!("ckc: codegen failed: {e}")))
}

/// Emit a single-file actor (the `compile_main_object` path). A single file sees
/// no stdlib closure, so it has no intrinsic fns and no providers — the maps are
/// empty, so in practice this lowers a trivial behavior (an effectful `spawn` body
/// would already have failed the front-end on the unresolved provider).
fn emit_single_file_actor(
    actor: ActorDecl<'_>,
    resolved: &ResolvedModule,
    src: &str,
    interner: &mut Interner,
) -> Result<Vec<u8>, CompileError> {
    let name = actor
        .name()
        .map(|n| n.text(src).to_owned())
        .ok_or_else(|| CompileError::Codegen("ckc: actor declaration has no name".to_owned()))?;
    let spawn_body = actor.spawn_slots().next().and_then(|s| s.body());
    emit_actor_entry(
        &name,
        spawn_body,
        resolved,
        &IntrinsicTargets::new(),
        &ProviderTable::default(),
        src,
        interner,
    )
}

/// Emit an actor object with a trivial (null-pointer) behavior — the order-5a
/// empty-`spawn` path: boot, spawn, despawn, with no body run between.
fn emit_trivial_actor(name: &str) -> Result<Vec<u8>, CompileError> {
    ck_lower::codegen::emit_actor_object(name, None)
        .map_err(|e| CompileError::Codegen(format!("ckc: codegen failed: {e}")))
}

/// Whether a lowered Floor IR body is an empty block (no statements, no tail) —
/// the shape an empty `spawn {}` lowers to. Such a behavior runs nothing, so it
/// stays the trivial null-pointer behavior rather than emitting an empty function.
fn is_empty_block(floor: &floor_ir::Body) -> bool {
    matches!(
        &floor.expr(floor.root()).kind,
        ExprKind::Block { stmts, tail } if stmts.is_empty() && tail.is_none()
    )
}

/// Re-link the loaded closure, find the app's `fn main`, resolve + lower its
/// body, and emit it via [`ck_lower::codegen::emit_fn_main_object`]. The closure
/// was already front-end-gated by [`crate::load::closure_load`]; this re-runs the
/// link + body resolution over the same parsed files to obtain the resolved body
/// the codegen path consumes (the gate dropped its resolved bodies). The intrinsic
/// table is built over the whole closure so a call to a stdlib floor op (e.g.
/// `StdoutLog::info`) lowers to its registered floor symbol.
fn emit_app_fn_main(loaded: &LoadedProject, app_root: &Path) -> Result<Vec<u8>, CompileError> {
    let mut interner = Interner::new();
    let analysis = analyze_closure(loaded, &mut interner);

    for f in loaded.module_files() {
        if !f.path.starts_with(app_root) {
            continue;
        }
        if let Some(bytes) = try_emit_fn_main(
            f,
            &analysis.linked,
            &analysis.effects,
            &analysis.intrinsics,
            &analysis.providers,
            &mut interner,
        )? {
            return Ok(bytes);
        }
    }
    Err(CompileError::NoMain(format!(
        "ckc: no `actor` or `fn main` declared in the app at `{}` to run",
        app_root.display()
    )))
}

/// Try to emit `f`'s `fn main` (if it declares one) as the run entry. `Ok(None)`
/// means this file has no `fn main` to run (the caller tries the next file);
/// `Ok(Some(bytes))` is the emitted object; `Err` is a real failure (an
/// un-bodied `main`, or a codegen error) the caller surfaces.
fn try_emit_fn_main(
    f: &LoadedFile,
    linked: &LinkedProject,
    effects: &ProjectEffectTable,
    intrinsics: &ck_lower::codegen::IntrinsicTargets,
    providers: &ProviderTable,
    interner: &mut Interner,
) -> Result<Option<Vec<u8>>, CompileError> {
    let Some(fn_decl) = find_fn_main(&f.tree, &f.src) else {
        return Ok(None);
    };
    let Some(module_id) = f
        .module_name()
        .and_then(|name| linked.modules.module(interner.intern(name)))
    else {
        return Ok(None);
    };
    let Some(scope) = linked.modules.scope(module_id) else {
        return Ok(None);
    };
    let main_sym = interner.intern("main");
    let Some(ItemRef::Fn(fn_id)) = scope.lookup(main_sym).map(|e| e.item) else {
        return Ok(None);
    };
    let resolved =
        resolve_module_bodies(&f.tree, &f.src, scope, &linked.modules, effects, interner);
    let body_idx = *resolved
        .bodies_by_fn
        .get(&fn_id)
        .ok_or_else(|| CompileError::NoMain("ckc: `main` has no resolved body".to_owned()))?;
    let body_node = fn_decl
        .body()
        .ok_or_else(|| CompileError::NoMain("ckc: `main` has no body".to_owned()))?;
    let hir = lower_body(body_node, &resolved.bodies[body_idx], &f.src, interner);
    // Codegen reads only spans + resolutions for this slice (literal bytes,
    // intrinsic identity), so the floor type side-table is empty here; the
    // whole-closure type-check is not run (the injected stdlib carries trapped
    // type-stage gaps, so type-checking it would not be clean).
    let floor = ck_lower::lower_body(&hir, &TypeckResults::default());
    // Compile-time DI: bind every interface op the body calls (`Log::info` →
    // `Resolution::Op`) to its provider `fn` via the sole-impl tree-search. A
    // 0 / 2+ provider count is a resolution error surfaced against this file
    // before codegen; a clean dispatch feeds the same intrinsic-call lowering a
    // concrete provider call already uses.
    let (dispatch, dispatch_diags) = build_op_dispatch(&floor, providers, interner);
    if !dispatch_diags.is_empty() {
        return Err(CompileError::FrontEnd(render_all(
            &dispatch_diags,
            &f.path.display().to_string(),
        )));
    }
    ck_lower::codegen::emit_fn_main_object(&floor, &f.src, intrinsics, &dispatch)
        .map(Some)
        .map_err(|e| CompileError::Codegen(format!("ckc: codegen failed: {e}")))
}

/// Build the **compile-time DI** dispatch for one body: every interface effect
/// operation it calls (`Log::info` → [`Resolution::Op`]) bound to the provider
/// `fn` that implements it, by the locked tree-search
/// (`docs/effects.md#resolving-an-effect-to-a-provider`). Each distinct [`OpId`]
/// the floor body references is resolved through its parent effect:
///
/// 1. `OpId → (EffectId, op-name)` via the interner's [`ck_hir::OpData`];
/// 2. tree-search the C2 provider table for that `EffectId`:
///    - **exactly one** provider implementing the op → use its `FnId`;
///    - **zero** providers (or a sole provider not implementing the op) →
///      **E0503**: the interface has no implementation in the build;
///    - **two or more** providers → **E0504**: ambiguous, and config-based
///      selection is not implemented yet (deferred), so it is an error for now.
///
/// Returns the `OpId → FnId` map (only the cleanly-resolved ops) and any
/// resolution diagnostics. The map feeds codegen, which never picks a provider —
/// the choice is made here, forced (one impl) or an error, never silently.
fn build_op_dispatch(
    floor: &floor_ir::Body,
    providers: &ProviderTable,
    interner: &Interner,
) -> (OpDispatch, Vec<Diagnostic>) {
    let mut dispatch = OpDispatch::new();
    let mut diagnostics = Vec::new();
    let mut seen = std::collections::HashSet::new();

    for expr in floor.iter() {
        let ExprKind::Ref(Resolution::Op(op_id)) = expr.kind else {
            continue;
        };
        // Each distinct op resolves once — a repeated call site reuses the bind
        // and never re-diagnoses.
        if !seen.insert(op_id) {
            continue;
        }
        let op_data = interner.op_data(op_id);
        let effect = op_data.effect;
        let op_name = op_data.name;
        let candidates = providers.providers(effect);
        let effect_name = interner.resolve(interner.effect_data(effect).name);
        match candidates {
            [] => diagnostics.push(no_provider(effect_name, op_name, expr.span, interner)),
            [only] => match only.op(op_name) {
                Some(fn_id) => dispatch.insert(op_id, fn_id),
                None => diagnostics.push(no_provider(effect_name, op_name, expr.span, interner)),
            },
            many => diagnostics.push(ambiguous_providers(
                effect_name,
                op_name,
                many,
                expr.span,
                interner,
            )),
        }
    }

    (dispatch, diagnostics)
}

/// Build **E0503**: an interface op (`Effect::op`) whose effect has no provider in
/// the build closure (no `mod … provides Effect`, or its sole provider does not
/// implement the op). The interface has no implementation to dispatch to.
fn no_provider(effect: &str, op: Symbol, span: Span, interner: &Interner) -> Diagnostic {
    let op = interner.resolve(op);
    Diagnostic::error(
        "E0503",
        format!(
            "effect `{effect}` has no provider — calling `{effect}::{op}` cannot \
             resolve; add a `mod … provides {effect}` that implements `{op}`"
        ),
        span,
    )
}

/// Build **E0504**: an interface op whose effect has two-or-more providers. Per
/// the locked algorithm a tie is broken only by the environment's config, and
/// config-based selection is not implemented yet, so an ambiguous interface call
/// is a resolution error for now — name a concrete provider directly instead.
fn ambiguous_providers(
    effect: &str,
    op: Symbol,
    candidates: &[ProviderEntry],
    span: Span,
    interner: &Interner,
) -> Diagnostic {
    let op = interner.resolve(op);
    let names = candidates
        .iter()
        .map(|p| interner.resolve(p.name))
        .collect::<Vec<_>>()
        .join(", ");
    Diagnostic::error(
        "E0504",
        format!(
            "effect `{effect}` has multiple providers ({names}) — calling the \
             interface `{effect}::{op}` is ambiguous; config-based provider \
             selection is not implemented yet, so name a concrete provider \
             directly (e.g. one of: {names})"
        ),
        span,
    )
}

/// Build the codegen-side intrinsic table over the whole closure: every
/// top-level `= intrinsic`-bodied `fn`, keyed by its resolved [`ck_hir::FnId`] to
/// its `(module, op)` qualified name. Codegen maps that pair to the floor symbol,
/// so a call's intrinsic-ness comes from the callee fn's registered identity, not
/// from the call site's text. Mirrors the resolver's `collect_unknown_intrinsics`
/// scan, but records the target context instead of checking membership.
fn build_intrinsic_targets(
    loaded: &LoadedProject,
    linked: &LinkedProject,
    interner: &mut Interner,
) -> ck_lower::codegen::IntrinsicTargets {
    let mut targets = ck_lower::codegen::IntrinsicTargets::new();
    for f in loaded.module_files() {
        let Some(module_id) = f
            .module_name()
            .and_then(|name| linked.modules.module(interner.intern(name)))
        else {
            continue;
        };
        let Some(scope) = linked.modules.scope(module_id) else {
            continue;
        };
        let Some(module_name) = f.module_name() else {
            continue;
        };
        for node in child_nodes(&f.tree) {
            let Some(DeclHead::Fn(fdecl)) = DeclHead::from_node(node) else {
                continue;
            };
            if !fdecl.is_intrinsic() {
                continue;
            }
            let Some(op) = fdecl.name().map(|n| n.text(&f.src)) else {
                continue;
            };
            if let Some(ItemRef::Fn(fn_id)) = scope.lookup(interner.intern(op)).map(|e| e.item) {
                targets.insert(fn_id, module_name.to_owned(), op.to_owned());
            }
        }
    }
    targets
}

/// The first `fn main` declaration in `tree`, in source order, if any. Mirrors
/// the single-file [`emit_main`] lookup.
fn find_fn_main<'a>(tree: &'a SyntaxNode, src: &str) -> Option<FnDecl<'a>> {
    child_nodes(tree)
        .filter_map(DeclHead::from_node)
        .find_map(|d| match d {
            DeclHead::Fn(f) if f.name().is_some_and(|n| n.text(src) == "main") => Some(f),
            _ => None,
        })
}

/// The link [`FileRole`] of a loaded closure file: a `.ckh` header links as a
/// header page, everything else as an impl page (mirrors [`crate::load`]).
fn file_role(f: &LoadedFile) -> FileRole {
    match f.kind {
        LoadedKind::Module { is_header: true } => FileRole::Header,
        _ => FileRole::Impl,
    }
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

/// The first `actor` declaration in `tree`, in source order, if any — the
/// [`ActorDecl`] projection (used to reach the actor's name and its `spawn` slot
/// body), where [`first_actor_name`] reads only the name string.
fn first_actor_decl(tree: &SyntaxNode) -> Option<ActorDecl<'_>> {
    child_nodes(tree)
        .filter_map(DeclHead::from_node)
        .find_map(|d| match d {
            DeclHead::Actor(a) => Some(a),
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
        .ok_or_else(|| CompileError::NoMain("ckc: no `main` function to run".to_owned()))?;

    let Some(entry) = scope.lookup(main_sym) else {
        return Err(CompileError::NoMain(
            "ckc: no `main` function to run".to_owned(),
        ));
    };
    let ItemRef::Fn(fn_id) = entry.item else {
        return Err(CompileError::NoMain(
            "ckc: `main` is not a function".to_owned(),
        ));
    };
    let body_idx = *resolved
        .bodies_by_fn
        .get(&fn_id)
        .ok_or_else(|| CompileError::NoMain("ckc: `main` has no resolved body".to_owned()))?;
    let resolved_body = &resolved.bodies[body_idx];
    let body_node = fn_decl
        .body()
        .ok_or_else(|| CompileError::NoMain("ckc: `main` has no body".to_owned()))?;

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
        .map_err(|e| CompileError::Codegen(format!("ckc: codegen failed: {e}")))
}

fn render_all(diags: &[Diagnostic], path: &str) -> String {
    let mut out = String::new();
    for diag in diags {
        out.push_str(&render_diag(diag, path));
    }
    out
}
