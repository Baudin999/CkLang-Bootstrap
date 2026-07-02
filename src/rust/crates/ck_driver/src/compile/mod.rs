//! Source → object bytes for `ckc run` — the front-end + F1/F2 compile path.
//!
//! `ckc run <file>.ck` needs a real binary; this module produces the object bytes
//! for the file's `main` function by *driving* the existing stages end-to-end:
//! the single-file front-end (lex / parse / effects / link / resolve), then the
//! type-check cascade (`ck_types`' signature lift + coherence / trait / field /
//! payload tables + `check_fn_body`), then F1 lowering (`ck_lower::lower_body`)
//! and F2 codegen (`ck_codegen::emit_object`). It *calls* the type checker
//! through its public API — it does not modify it. The driver is the integration
//! point: lowering emits the object, the linker ([`crate::link`]) turns it into a
//! binary, the container ([`crate::container`]) runs it.
//!
//! F2 scope only: the file must declare a `main` whose body is in the literal /
//! arithmetic subset the Cranelift backend supports; anything else surfaces as a
//! codegen error. Wider language coverage rides the R-cascade, not F3.

use std::path::Path;

use ck_codegen::{ActorBehavior, AssertOps, IntrinsicTargets, OpDispatch, UserFn};
use ck_diag::{Diagnostic, render as render_diag};
use ck_hir::{Interner, ItemRef, ModuleId, Symbol};
use ck_load::{LoadedFile, LoadedKind, LoadedProject};
use ck_lower::floor_ir;
use ck_resolve::{
    FileRole, LinkedProject, ModuleFile, ModuleSource, ProjectEffectTable, ProviderTable,
    ResolvedBody, ResolvedModule, collect_project_effects, collect_project_providers, link_project,
    lower_body, resolve_module_bodies,
};
use ck_span::FileId;
use ck_syntax::{ActorDecl, DeclHead, FnDecl, SyntaxNode, child_nodes};

use crate::config::{self, EnvConfig};
use crate::dispatch::build_op_dispatch;
use crate::user_fns::{DiscoveryCx, LoweredUserFn, collect_user_fns};
use ck_types::{
    FieldTypeTable, ParsedModule, PayloadTypeTable, ProjectCoherenceTable, SignatureTable,
    TraitMethodTable, build_coherence_table, build_field_types, build_payload_types,
    build_trait_methods, check_field_rules, check_fn_body, lift_signatures,
};

mod arena;
mod fn_main;
pub(crate) mod maps;
mod mem;
mod mock;
pub(crate) mod mono;
pub(crate) mod raise;
mod recursion;
mod supervisor;
mod test_compile;
mod testfloor;
pub(crate) mod typecheck;

use maps::{build_intrinsic_targets, build_variant_tags};

pub use mem::actor_arena_size;
pub use recursion::{AppRecursion, analyze_app_recursion};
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

/// Wrap a pass-level lowering failure ([`ck_lower::LowerError`], LC2 — e.g. a
/// payload-`match` the pass cannot desugar until LC5) as a compile error, the
/// same user-visible surface a codegen failure takes.
pub(crate) fn lowering_failed(e: &ck_lower::LowerError) -> CompileError {
    CompileError::Codegen(format!("ckc: lowering failed: {e}"))
}

pub use crate::link::LinkMode;

/// The driver-settled **pass fact tables the freestanding paths arm together**
/// — FS5-Arena's alloc retarget, `FS7a`'s supervisor special forms, FS-test's
/// test-floor forms. Armed iff the loaded closure ships the live CkLang unit
/// (absent from `stdlib_old`), so every libc path lowers bit-identically.
#[derive(Clone, Copy, Default)]
pub(crate) struct SeamFacts {
    /// The FS5-Arena alloc-retarget table.
    pub(crate) arena: ck_lower::ArenaFacts,
    /// The `FS7a` supervisor special-form table.
    pub(crate) supervisor: ck_lower::SupervisorFacts,
    /// The FS-test special-form table (the freestanding `ckc test` path's).
    pub(crate) test: ck_lower::TestFacts,
}

/// The project-global type-check tables `check_fn_body` consults, owned together
/// so they outlive the per-fn borrow of the interner. `pub(crate)` (LC1): the
/// lowering sites outside this module (`crate::user_fns`) re-run the body checker
/// against these tables to obtain the per-body `TypeckResults` they lower with.
pub(crate) struct Tables {
    pub(crate) signatures: SignatureTable,
    pub(crate) coherence: ProjectCoherenceTable,
    pub(crate) trait_methods: TraitMethodTable,
    pub(crate) field_types: FieldTypeTable,
    pub(crate) payload_types: PayloadTypeTable,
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
    // An actor binary auto-spawns its declared actor at boot (order-5a), its
    // `spawn` body the behavior; a `fn main` file keeps the F1/F2 literal path.
    if let Some(actor) = first_actor_decl(&parse_out.tree) {
        let scope = module_scope(&linked, module);
        return emit_single_file_actor(actor, &resolved, &src, &mut interner, (&tables, scope));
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
    // FS5.2 — enforce the recursion-safety rule: every call cycle must declare a
    // `rec<N>` depth bound (E0901), and a `rec<N>` on a non-recursive fn is
    // rejected (E0902). Runs on the front-end-clean closure, before any emit.
    if let Some(rendered) = recursion::analyze_app_recursion(app_root, stdlib_root)?.rendered {
        return Err(CompileError::FrontEnd(rendered));
    }
    // An `actor` entry wins when present. `FS7a`: a closure that ships the live
    // CkLang `Supervisor.ck` (+ `Arena.ck`) runs the actor's whole lifecycle in
    // CkLang and links FREESTANDING — an explicit opt-in via the stdlib the run
    // resolves against; the default (`stdlib_old`) actor path stays the order-5a
    // libc + `ck_rt` lifecycle (with its full meta-event stream) until FS7b/FS8.
    // A `fn main` entry chooses its link mode by what its body lowers to (FS1).
    if first_app_actor(&loaded, app_root).is_some() {
        if let Some(bytes) = supervisor::try_emit_app_actor_freestanding(&loaded, app_root)? {
            return Ok((bytes, LinkMode::Freestanding));
        }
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
        target: None, // only the freestanding test path arms the retarget (FS-test)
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
    let tables = typecheck::typecheck_app_closure(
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
        let cx = DiscoveryCx {
            tree: &f.tree,
            src: &f.src,
            scope,
            resolved: &resolved,
            intrinsics: &analysis.intrinsics,
            tables: &tables,
            // The actor path keeps the `ck_rt_alloc` interim until FS8.
            seam: SeamFacts::default(),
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
            (&tables, scope),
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
/// path does. `typing` is the project-global type tables + the entry module's
/// scope: the spawn body's `TypeckResults` are re-checked against them so the
/// Floor IR lowers **typed** (LC1). An empty `spawn {}` lowers to an empty block
/// and stays the order-5a trivial (null-pointer) behavior, so the empty-body
/// actor fixtures keep their exact three-event lifecycle with nothing printed.
#[allow(clippy::too_many_arguments)] // the actor-entry inputs are irreducible: name, body, resolutions, the two DI maps, the env config, source, interner, the S1 discovery context, and the LC1 typing pair.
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
    typing: (&Tables, &ck_hir::ModuleScope),
) -> Result<Vec<u8>, CompileError> {
    let (tables, scope) = typing;
    let lowered =
        spawn_body.and_then(|node| resolved.slot_bodies.get(&node.span).map(|rb| (node, rb)));
    let Some((body_node, resolved_body)) = lowered else {
        return emit_trivial_actor(name);
    };
    let hir = lower_body(body_node, resolved_body, src, interner);
    let types =
        typecheck::slot_body_types(&hir, body_node, resolved_body, tables, src, scope, interner);
    // LC10: the spawn body lowers with the module's raise facts, so a raise
    // in the behavior (or a call into a may-raise fn) desugars — the actor
    // boundary reports the crash (`ActorCrashed` + `Despawned { Crashed }`).
    // Inert (bit-identical) when the module never raises.
    let raise_facts = raise::build_raise_facts(interner, &tables.field_types, resolved);
    let floor = ck_lower::lower_body_full(
        &hir,
        &types,
        src,
        ck_lower::ListMethods::default(),
        &[],
        &ck_lower::VariantFacts::default(),
        &ck_lower::GenericStamps::default(),
        &raise_facts,
        // The actor path keeps the `ck_rt_alloc` interim until FS8 — its
        // arena events measure ck_rt's Rust arena, so all three fact tables
        // stay inert (an early retarget would falsify the meta stream).
        ck_lower::ArenaFacts::default(),
        ck_lower::SupervisorFacts::default(),
        ck_lower::TestFacts::default(),
    )
    .map_err(|e| lowering_failed(&e))?;
    if floor.is_empty() {
        return emit_trivial_actor(name);
    }
    // S1: discover + lower the transitive user-fn callees the body reaches.
    // The actor entry threads no LC6 stamps yet (a generic call in a `spawn`
    // body is an honest discovery error) — a fresh registry still lets a
    // discovered callee's own generic calls stamp.
    let user_fns = match discovery {
        Some(cx) => {
            let mut mono = mono::MonoTable::new();
            collect_user_fns(&floor, cx, interner, &mut mono, Vec::new())?
        }
        None => Vec::new(),
    };
    let user_fn_refs = user_fn_refs(&user_fns);
    // Compile-time DI over the spawn body AND every user-fn body (an interface op
    // like `Log::info` may be called inside a callee, not just the entry body).
    let dispatch = resolve_dispatch(
        &floor, &user_fns, providers, config, interner, name, asserts,
    )?;
    let variants = build_variant_tags(interner);
    ck_codegen::emit_actor_object(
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
            ret: u.ret.clone(),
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
    typing: (&Tables, &ck_hir::ModuleScope),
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
        typing,
    )
}

/// Emit an actor object with a trivial (null-pointer) behavior — the order-5a
/// empty-`spawn` path: boot, spawn, despawn, with no body run between.
fn emit_trivial_actor(name: &str) -> Result<Vec<u8>, CompileError> {
    ck_codegen::emit_actor_object(name, None)
        .map_err(|e| CompileError::Codegen(format!("ckc: codegen failed: {e}")))
}

/// Re-link the loaded closure, find the app's `fn main`, resolve + lower its
/// body, and emit it via [`ck_codegen::emit_fn_main_object`]. The closure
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
    let tables = typecheck::typecheck_app_closure(
        loaded,
        app_root,
        &analysis.linked,
        &analysis.effects,
        typecheck::Surface::Run,
        &mut interner,
    )?;

    // `try_emit_fn_main` borrows the whole loaded closure (for cross-module
    // provider lowering, FS3), so find the app-owned `fn main` file first, then
    // emit with the closure in hand.
    let entry = loaded
        .module_files()
        .find(|f| f.path.starts_with(app_root) && find_fn_main(&f.tree, &f.src).is_some());
    if let Some(f) = entry
        && let Some(emitted) =
            fn_main::try_emit_fn_main(f, loaded, &analysis, &env_config, &tables, &mut interner)?
    {
        return Ok(emitted);
    }
    Err(CompileError::NoMain(format!(
        "ckc: no `actor` or `fn main` declared in the app at `{}` to run",
        app_root.display()
    )))
}

/// The first `fn main` declaration in `tree`, in source order, if any. Mirrors
/// the single-file [`emit_main`] lookup.
/// The per-`LocalId` binder names of a resolved body, in dense `LocalId` order —
/// the driver-side input the Floor IR lowering ([`ck_lower::lower_body_with`])
/// reads to lower a record destructure `let Point { x, y } = r` to field-name →
/// local [`ck_lower::floor_ir::FieldBind`]s (R2c). `ck_lower` holds no interner,
/// so it cannot recover a binder's name itself; the resolver already interned
/// each ([`ResolvedBody::locals`]), so this is a cheap projection.
fn local_binder_names(resolved: &ResolvedBody) -> Vec<Symbol> {
    resolved.locals.iter().map(|l| l.name).collect()
}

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

/// The merged scope of a linked module. Every module the linker admitted has
/// one — a missing scope is a linker-invariant break, not a user error (the
/// same invariant [`resolve_one`] and [`emit_main`] rely on).
fn module_scope(linked: &LinkedProject, module: ModuleId) -> &ck_hir::ModuleScope {
    linked
        .modules
        .scope(module)
        .expect("linked module has a scope")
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
    let floor = ck_lower::lower_body(&body, &types, src).map_err(|e| lowering_failed(&e))?;
    ck_codegen::emit_object(&floor)
        .map_err(|e| CompileError::Codegen(format!("ckc: codegen failed: {e}")))
}

fn render_all(diags: &[Diagnostic], path: &str) -> String {
    let mut out = String::new();
    for diag in diags {
        out.push_str(&render_diag(diag, path));
    }
    out
}
