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
use ck_hir::{Interner, ItemRef, ModuleId};
use ck_load::{LoadedFile, LoadedKind, LoadedProject};
use ck_lower::codegen::{ActorBehavior, AssertOps, IntrinsicTargets, OpDispatch, UserFn};
use ck_lower::floor_ir::{self, ExprKind};
use ck_resolve::{
    FileRole, LinkedProject, ModuleFile, ModuleSource, ProjectEffectTable, ProviderTable,
    ResolvedModule, collect_project_effects, collect_project_providers, link_project, lower_body,
    resolve_module_bodies,
};
use ck_span::FileId;
use ck_syntax::{ActorDecl, DeclHead, FnDecl, SyntaxNode, child_nodes};

use crate::config::{self, EnvConfig};
use crate::dispatch::build_op_dispatch;
use crate::user_fns::{DiscoveryCx, LoweredUserFn, collect_user_fns};
use ck_types::{
    FieldTypeTable, ParsedModule, PayloadTypeTable, ProjectCoherenceTable, SignatureTable,
    TraitMethodTable, TypeckResults, build_coherence_table, build_field_types, build_payload_types,
    build_trait_methods, check_field_rules, check_fn_body, lift_signatures,
};

mod maps;
mod mock;
mod test_compile;
mod typecheck;

use maps::{build_intrinsic_targets, build_variant_tags};

pub use test_compile::compile_tests_object;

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

pub use crate::link::LinkMode;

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
) -> Result<(Vec<u8>, LinkMode), CompileError> {
    let crate::load::ClosureLoad {
        loaded,
        diagnostics,
    } = crate::load::closure_load(app_root, stdlib_root);
    if let Some(rendered) = render_closure_diagnostics(&diagnostics) {
        return Err(CompileError::FrontEnd(rendered));
    }
    // An `actor` entry wins when present (the order-5a lifecycle path, running the
    // `spawn` body as the actor's behavior, always on the libc + `ck_rt` link
    // until FS8); a `fn main` entry chooses its link mode by what its body lowers
    // to (FS1: an empty body goes freestanding). Preferring the actor is unchanged.
    if first_app_actor(&loaded, app_root).is_some() {
        return Ok((emit_app_actor(&loaded, app_root)?, LinkMode::LibcFloor));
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
    /// The ambient `Assert` built-in op handles, for lowering `Assert::*` (P2.1).
    asserts: AssertOps,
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
    let asserts = AssertOps {
        check: Some(effects.builtin_assert.check),
        equal: Some(effects.builtin_assert.equal),
    };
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
        asserts,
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
    let env_config = config::load_env_config(app_root, config::DEFAULT_ENV);
    typecheck::typecheck_app_closure(
        loaded,
        app_root,
        &analysis.linked,
        &analysis.effects,
        typecheck::Surface::Run,
        &mut interner,
    )?;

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
            .ok_or_else(|| {
                CompileError::Codegen("ckc: actor declaration has no name".to_owned())
            })?;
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
        let signatures = lift_signatures(
            std::iter::once(ParsedModule {
                tree: &f.tree,
                src: &f.src,
                module: module_id,
            }),
            &analysis.linked.modules,
            &mut interner,
        );
        let cx = DiscoveryCx {
            tree: &f.tree,
            src: &f.src,
            scope,
            resolved: &resolved,
            intrinsics: &analysis.intrinsics,
            signatures: &signatures,
        };
        return emit_actor_entry(
            &name,
            spawn_body,
            &resolved,
            &analysis.intrinsics,
            &analysis.providers,
            &env_config,
            &f.src,
            &mut interner,
            Some(&cx),
            analysis.asserts,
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
#[allow(clippy::too_many_arguments)] // the actor-entry inputs are irreducible: name, body, resolutions, the two DI maps, the env config, source, interner, and the S1 discovery context.
fn emit_actor_entry(
    name: &str,
    spawn_body: Option<&SyntaxNode>,
    resolved: &ResolvedModule,
    intrinsics: &IntrinsicTargets,
    providers: &ProviderTable,
    config: &EnvConfig,
    src: &str,
    interner: &mut Interner,
    discovery: Option<&DiscoveryCx<'_, '_>>,
    asserts: AssertOps,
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
    // S1: discover + lower the transitive user-fn callees the body reaches.
    let user_fns = match discovery {
        Some(cx) => collect_user_fns(&floor, cx, interner)?,
        None => Vec::new(),
    };
    let user_fn_refs = user_fn_refs(&user_fns);
    // Compile-time DI over the spawn body AND every user-fn body (an interface op
    // like `Log::info` may be called inside a callee, not just the entry body).
    let dispatch = resolve_dispatch(
        &floor, &user_fns, providers, config, interner, name, asserts,
    )?;
    let variants = build_variant_tags(interner);
    ck_lower::codegen::emit_actor_object(
        name,
        Some(ActorBehavior {
            body: &floor,
            src,
            intrinsics,
            dispatch: &dispatch,
            user_fns: &user_fn_refs,
            asserts,
            variants: &variants,
        }),
    )
    .map_err(|e| CompileError::Codegen(format!("ckc: codegen failed: {e}")))
}

/// Borrow each discovered [`LoweredUserFn`] as a codegen [`UserFn`]: the owned
/// Floor IR body and parameter list are borrowed, and all callees share the
/// entry module's `src` (discovery is same-module for this slice).
fn user_fn_refs<'a>(fns: &'a [LoweredUserFn<'a>]) -> Vec<UserFn<'a>> {
    fns.iter()
        .map(|u| UserFn {
            fn_id: u.fn_id,
            body: &u.body,
            src: u.src,
            params: &u.params,
            param_base: u.param_base,
        })
        .collect()
}

/// Build the compile-time DI dispatch over the entry body plus every user-fn body
/// (one seen-set across all), rendering any resolution diagnostics against
/// `label`. A concrete provider call needs no entry; an interface op resolves to
/// its sole provider `fn`, and a 0 / 2+ provider count is a resolution error. The
/// production paths carry no test mocks, so the pre-binding map is empty; the
/// test path builds its own mock-aware dispatch (E2, [`test_compile`]).
fn resolve_dispatch(
    entry: &floor_ir::Body,
    user_fns: &[LoweredUserFn<'_>],
    providers: &ProviderTable,
    config: &EnvConfig,
    interner: &Interner,
    label: &str,
    asserts: AssertOps,
) -> Result<OpDispatch, CompileError> {
    let mut bodies: Vec<&floor_ir::Body> = Vec::with_capacity(user_fns.len() + 1);
    bodies.push(entry);
    bodies.extend(user_fns.iter().map(|u| &u.body));
    let no_mocks = std::collections::HashMap::new();
    let (dispatch, diags) =
        build_op_dispatch(&bodies, providers, config, interner, asserts, &no_mocks);
    if !diags.is_empty() {
        return Err(CompileError::FrontEnd(render_all(&diags, label)));
    }
    Ok(dispatch)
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
        // A single file sees no app directory (and no closure), so no config: an
        // interface op with a multi-provider tie could not arise here anyway.
        &EnvConfig::default(),
        src,
        interner,
        None,
        AssertOps::default(),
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
fn emit_app_fn_main(
    loaded: &LoadedProject,
    app_root: &Path,
) -> Result<(Vec<u8>, LinkMode), CompileError> {
    let mut interner = Interner::new();
    let analysis = analyze_closure(loaded, &mut interner);
    let env_config = config::load_env_config(app_root, config::DEFAULT_ENV);
    typecheck::typecheck_app_closure(
        loaded,
        app_root,
        &analysis.linked,
        &analysis.effects,
        typecheck::Surface::Run,
        &mut interner,
    )?;

    for f in loaded.module_files() {
        if !f.path.starts_with(app_root) {
            continue;
        }
        if let Some(emitted) = try_emit_fn_main(
            f,
            &analysis.linked,
            &analysis.effects,
            &analysis.intrinsics,
            &analysis.providers,
            &env_config,
            &mut interner,
            analysis.asserts,
        )? {
            return Ok(emitted);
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
#[allow(clippy::too_many_arguments)] // irreducible: the closure file, the link + effect tables, the two DI maps, the env config, interner, and the ambient asserts.
fn try_emit_fn_main(
    f: &LoadedFile,
    linked: &LinkedProject,
    effects: &ProjectEffectTable,
    intrinsics: &ck_lower::codegen::IntrinsicTargets,
    providers: &ProviderTable,
    config: &EnvConfig,
    interner: &mut Interner,
    asserts: AssertOps,
) -> Result<Option<(Vec<u8>, LinkMode)>, CompileError> {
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

    // Freestanding staging (`stdlib.md` §8): a `fn main` whose body needs no `ck_rt`
    // floor — empty (FS1) or syscall-leaf calls with literal args (FS2) — links no-libc.
    if ck_lower::codegen::fn_main_is_freestanding(&floor, intrinsics) {
        let bytes = ck_lower::codegen::emit_fn_main_object_freestanding(&floor, &f.src, intrinsics)
            .map_err(|e| CompileError::Codegen(format!("ckc: codegen failed: {e}")))?;
        return Ok(Some((bytes, LinkMode::Freestanding)));
    }

    // S1: discover + lower the transitive user-fn callees `main` reaches.
    let user_fns = crate::user_fns::discover_main_user_fns(
        f, module_id, scope, &resolved, linked, intrinsics, &floor, interner,
    )?;
    let user_fn_refs = user_fn_refs(&user_fns);
    // Compile-time DI over `main` AND every user-fn body (an interface op may be
    // called inside a callee). A 0 / 2+ provider count is a resolution error.
    let label = f.path.display().to_string();
    let dispatch = resolve_dispatch(
        &floor, &user_fns, providers, config, interner, &label, asserts,
    )?;
    let variants = build_variant_tags(interner);
    ck_lower::codegen::emit_fn_main_object(
        &floor,
        &f.src,
        intrinsics,
        &dispatch,
        &user_fn_refs,
        asserts,
        &variants,
    )
    .map(|bytes| Some((bytes, LinkMode::LibcFloor)))
    .map_err(|e| CompileError::Codegen(format!("ckc: codegen failed: {e}")))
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
