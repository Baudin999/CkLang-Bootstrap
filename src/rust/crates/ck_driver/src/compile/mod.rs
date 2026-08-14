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

use ck_codegen::{AssertOps, IntrinsicReshape, IntrinsicTargets, OpDispatch, UserFn};

/// Re-exported so callers of this module's public compile entries can NAME the
/// backend level those entries take ([`compile_main_object`],
/// [`compile_project_object`]); without it the parameter type is unspellable
/// outside the crate.
pub use ck_codegen::BackendOpt;
use ck_diag::{Diagnostic, render_file};
use ck_hir::{Interner, ItemRef, ModuleId, Symbol};
use ck_load::{LoadedFile, LoadedKind, LoadedProject};
use ck_lower::floor_ir;
use ck_resolve::{
    FileRole, LinkedProject, ModuleFile, ModuleSource, ProjectEffectTable, ProviderTable,
    ResolvedBody, ResolvedModule, collect_project_effects, collect_project_providers, link_project,
    lower_body, resolve_module_bodies,
};
use ck_span::{FileId, Span};
use ck_syntax::{ActorDecl, DeclHead, FnDecl, SyntaxNode, child_nodes};

use crate::config;
use crate::user_fns::LoweredUserFn;
use ck_types::{
    FieldTypeTable, ParsedModule, PayloadTypeTable, ProjectCoherenceTable, SignatureTable,
    TraitMethodTable, build_coherence_table, build_field_types, build_payload_types,
    build_trait_methods, check_field_rules, check_fn_body, check_impl_conformance, lift_signatures,
};

mod arena;
mod const_fold;
mod cross_module;
/// The compile-time DI dispatch over an entry's lowered bodies — split from
/// this file for the R3 cap when the provider call surface widened it.
mod di;
mod fn_main;
/// The per-fn frame reconciliation the emit path measures (`plan_call_stack`).
pub mod frames;
pub mod literal_claims;
pub(crate) mod maps;
mod mem;
pub(crate) mod mono;
pub(crate) mod placement;
pub(crate) mod raise;
pub(crate) mod record_abi;
mod recursion;
pub(crate) mod seat_resolve;
mod sizes;
mod sizing;
mod test_compile;
mod testfloor;
pub(crate) mod typecheck;

pub(crate) use maps::{assert_ops, build_actor_provides, compiler_lowered_ops, provider_sources};
use maps::{build_intrinsic_reshape, build_intrinsic_targets, build_variant_tags};

pub use mem::actor_arena_size;
pub use recursion::{AppRecursion, analyze_app_recursion};
pub use sizes::NOT_COMPOSED;
pub use sizes::{GENERATOR as SIZES_GENERATOR, app_footprint_faults, app_sizes};
pub use test_compile::compile_tests_object;

/// A failure to compile a `.ck` file to object bytes.
#[derive(Debug)]
pub enum CompileError {
    /// The file could not be read, or the front-end / type-check cascade raised
    /// diagnostics. Carries a rendered, ready-to-print message.
    FrontEnd(String),
    /// The file resolved cleanly but declares no `main` function to run.
    NoMain(String),
    /// A driver-level monomorphization / stamping failure (LC6): a generic call
    /// with no manifest instantiation, an unsubstituted type variable, a
    /// cross-instantiation self-recursion, or a stamp explosion. A *driver*
    /// decision, not a backend one — split out of [`Self::Codegen`] so that
    /// variant can carry the real `ck_codegen::CodegenError`. Carries a
    /// ready-to-print message.
    Monomorphize(String),
    /// F1 lowering (HIR → Floor IR) refused a construct. Carries the pass error
    /// **itself**, not its rendered text, so a caller can match on the reason
    /// (`ck_lower::LowerError::kind`) rather than on prose — the capability
    /// matrix (`tests/capability/`) pins cells to the variant.
    Lowering(ck_lower::LowerError),
    /// `main`'s body is outside the F2 Cranelift subset (or another codegen
    /// failure). Carries the backend error itself, for the same reason
    /// [`Self::Lowering`] does.
    Codegen(ck_codegen::CodegenError),
    /// A single `.ck` file declares an `actor`: the actor lifecycle is the
    /// stdlib's CkLang floor, which a single-file compile has no closure to
    /// resolve. (`ckc test` no longer lands here — the test path compiles
    /// again; see [`test_compile::compile_tests_object`].)
    ActorRuntimeRemoved,
}

impl std::fmt::Display for CompileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::FrontEnd(m) | Self::NoMain(m) | Self::Monomorphize(m) => write!(f, "{m}"),
            Self::Lowering(e) => write!(f, "ckc: lowering failed: {e}"),
            Self::Codegen(e) => write!(f, "ckc: codegen failed: {e}"),
            Self::ActorRuntimeRemoved => write!(
                f,
                "ckc: the actor runtime is being re-expressed in CkLang and does not run yet"
            ),
        }
    }
}

impl std::error::Error for CompileError {}

/// The driver-settled **pass fact tables the entry paths arm together** —
/// FS5-Arena's alloc retarget, FS-test's test-cell special forms, and the
/// MA1.2 loop-bound table. Armed off the loaded closure's live CkLang units; a
/// closure missing a unit leaves its half inert, and the lowering/codegen then
/// fails honestly at the first construct that needed it (FS8: no libc fallback
/// exists).
#[derive(Clone, Copy, Default)]
pub(crate) struct SeamFacts {
    /// The FS5-Arena alloc-retarget table.
    pub(crate) arena: ck_lower::ArenaFacts,
    /// The FS-test test-cell special-form table (`docs/testing.md`). Armed
    /// only on the `ckc test` path ([`testfloor`]); inert everywhere else, so
    /// a `Test::head()` outside a test compile stays an ordinary `Call` that
    /// codegen refuses honestly.
    pub(crate) test: ck_lower::TestFacts,
    /// The MA1.2 loop-bound table (the `while<N>` exceeded target).
    pub(crate) loops: ck_lower::LoopFacts,
}

/// The project-global type-check tables `check_fn_body` consults, owned together
/// so they outlive the per-fn borrow of the interner. `pub(crate)` (LC1): the
/// lowering sites outside this module (`crate::user_fns`) re-run the body checker
/// against these tables to obtain the per-body `TypeckResults` they lower with.
///
/// `Default` so a caller that only needs a subset of the fields (`--mem`'s
/// [`mem::actor_arena_size`], which builds `field_types`/`payload_types` but
/// skips the full type-check cascade) can build a minimal instance to feed
/// [`seat_resolve::resolve_desugar_seats`] rather than re-deriving the ABI
/// layout table by a second route.
#[derive(Default)]
pub(crate) struct Tables {
    pub(crate) signatures: SignatureTable,
    pub(crate) coherence: ProjectCoherenceTable,
    pub(crate) trait_methods: TraitMethodTable,
    /// The const-eval body provider — the lowered impl / floor bodies a
    /// size-generic impl head's result arithmetic folds through (OQ#25). Empty
    /// unless the closure path builds it over the whole stdlib closure.
    pub(crate) const_eval: ck_types::ConstEvalBodies,
    pub(crate) field_types: FieldTypeTable,
    pub(crate) payload_types: PayloadTypeTable,
    /// The checker-visible TYPE seats of the §2a-generated routing text
    /// (`ck_types::SeatTypes`, settled by `seat_resolve`): span-keyed
    /// expressions the body checker records at their seated type — "the
    /// record IS its base word". Empty on the single-file path and for every
    /// actor-free closure.
    pub(crate) type_seats: ck_types::SeatTypes,
    /// The CONST seats resolved to their numbers (span → value, settled by
    /// `seat_resolve`): merged into each body's `ck_lower::SeatFacts` so a
    /// generated `0::usize` placeholder lowers to the number the driver
    /// settled — a message record's ABI byte width for the routing text's
    /// block sizing, and a provider instance's roster position for the
    /// forwarders (owner ruling #38).
    pub(crate) seat_consts: std::collections::HashMap<Span, u32>,
    /// The PLACEMENT seats resolved to their fields (span → the declared
    /// instance's `(offset, plex bytes)`, settled by `placement`): merged into
    /// each body's `ck_lower::SeatFacts` so the boot's generated `0::usize`
    /// placeholder lowers to the address of that instance's field in the
    /// program plex (owner ruling #43).
    pub(crate) plex_seats: std::collections::HashMap<Span, ck_lower::PlexField>,
    /// The program plex the placement folded — one row per placed instance,
    /// the footprint report's input (`sizes::program`). Empty for every
    /// program that declares no registered instance.
    pub(crate) plex: placement::ProgramPlex,
}

/// Compile the `main` function of `path` to a Cranelift object's bytes.
///
/// # Errors
/// [`CompileError::FrontEnd`] for an unreadable file or any front-end /
/// type-check diagnostic; [`CompileError::NoMain`] if no `main` is declared;
/// [`CompileError::Lowering`] / [`CompileError::Codegen`] if `main`'s body is
/// outside the F1/F2 subset.
pub fn compile_main_object(path: &Path, opt: BackendOpt) -> Result<Vec<u8>, CompileError> {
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
        return Err(CompileError::FrontEnd(render_all(&diags, &path_str, &src)));
    }
    // An `actor` needs the stdlib closure (the CkLang `Supervisor.ck` floor
    // runs its lifecycle since FS7a/FS8) — a single `.ck` file has none, so
    // this is an honest error, not a silently-trivial run.
    if first_actor_decl(&parse_out.tree).is_some() {
        return Err(CompileError::ActorRuntimeRemoved);
    }
    emit_main(
        &parse_out.tree,
        &src,
        module,
        &linked,
        &resolved,
        &tables,
        &mut interner,
        opt,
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
/// `fn main`; [`CompileError::Lowering`] / [`CompileError::Codegen`] if the entry
/// fails to lower or assemble.
pub fn compile_project_object(
    app_root: &Path,
    stdlib_root: &Path,
    opt: BackendOpt,
) -> Result<Vec<u8>, CompileError> {
    compile_project_program(app_root, stdlib_root, opt).map(|p| p.object)
}

/// [`compile_project_object`] plus the per-fn frame reconciliation measured
/// while emitting it — the same one compile, so the object and the frames that
/// price it can never be two different programs. The `declared >= emitted`
/// gate reads this ([`frames`], questions.md #46 ruling (6)).
///
/// # Errors
/// As [`compile_project_object`].
pub fn compile_project_program(
    app_root: &Path,
    stdlib_root: &Path,
    opt: BackendOpt,
) -> Result<frames::EmittedProgram, CompileError> {
    // Build the exotic-literal matcher ONCE (the unified builder, debt #72): the
    // harness + settled claims share one interner, so a claimed literal both lexes
    // to a `TypedLit` token AND const-folds to its representation word. The whole
    // compile — diagnostics and emit — reads the SAME matcher-lexed closure, so
    // the fold's `TypedLit` spans line up with the emitted body (`plan_literals`
    // §5, slice 8d-i·b). The stdlib always declares its 8 claims, so the harness
    // is built every compile; an app with no claimed literal is a pure no-op
    // (empty fold map ⇒ byte-identical Floor IR).
    let (harness, claims, stdlib_files) =
        crate::matcher_eval::build_matcher_and_claims(stdlib_root);
    let matcher = crate::literal_lex::ClaimMatcher::new(&claims, &harness);
    let load = crate::load::closure_load_resumed(app_root, stdlib_root, &matcher, stdlib_files);
    if let Some(rendered) = render_closure_diagnostics(&load) {
        return Err(CompileError::FrontEnd(rendered));
    }
    let loaded = load.loaded;
    // FS5.2 — enforce the recursion-safety rule: every call cycle must declare a
    // `rec<N>` depth bound (E0901), and a `rec<N>` on a non-recursive fn is
    // rejected (E0902). Runs on the front-end-clean closure just loaded above —
    // never a second load of the same closure through the path-taking entry.
    if let Some(rendered) = recursion::analyze_loaded_recursion(&loaded, app_root).rendered {
        return Err(CompileError::FrontEnd(rendered));
    }
    // One entry shape (docs/bootstrap.md §1): a plain app runs its own
    // `fn main`; an actor app runs the stdlib `Bootstrap.ck`'s `fn main`, which
    // spawns the first actor and drives its lifecycle over the CkLang
    // `Supervisor.ck` / `Meta.ck` floor. `emit_app_fn_main` chooses between them.
    emit_app_fn_main(&loaded, app_root, opt, &matcher, &claims)
}

/// The whole-closure analysis the two entry-emit paths share: the cross-module
/// link result, the project effect table, the codegen intrinsic table, and the
/// C2 provider table. Built once over the already-front-end-gated closure (the
/// collectors' diagnostics are dropped here).
struct ClosureAnalysis {
    effects: ProjectEffectTable,
    linked: LinkedProject,
    intrinsics: IntrinsicTargets,
    /// The intrinsic-body operand reshape map (parallel to `intrinsics`):
    /// `Floor::address_at`'s `base.offset` projection, replayed at the call site.
    reshape: IntrinsicReshape,
    providers: ProviderTable,
    /// The ambient `Assert` built-in op handles, for lowering `Assert::*` (P2.1).
    asserts: AssertOps,
    /// Every operation the COMPILER lowers rather than dispatching to a
    /// provider (`maps::compiler_lowered_ops`) — the set provider DI skips, on
    /// both the emit path and the check path.
    lowered: std::collections::HashSet<ck_hir::OpId>,
    /// The provider TABLE's own diagnostics (E0502 unknown effect, E0507
    /// unsupplied operation).
    ///
    /// Kept rather than dropped so the emit path reports exactly what
    /// `ckc check` does. `ckc check` gained provider DI in the same commit that
    /// added E0507; had these stayed dropped here, the two commands would have
    /// disagreed AGAIN — the check reporting a provider's missing operation and
    /// the build mentioning only the call site that tripped over it — which is
    /// the divergence this whole slice exists to remove.
    provider_diags: Vec<Diagnostic>,
    /// The closure-global may-raise fn set (LC10, closed cross-module at
    /// `MA3a`): unioned into every per-module [`ck_lower::RaiseFacts`] so a
    /// cross-module call to a raising fn (`Mailbox::enqueue`) gets its
    /// post-call cell check.
    may_raise: std::collections::HashSet<ck_hir::FnId>,
    /// The roster ↔ provider-actor join (owner rulings #31/#38): which declared
    /// instance a stateful provider's operations resolve to. Built here because
    /// this is the one chokepoint every emit path funnels through, exactly as
    /// the provider table itself is.
    instances: crate::instances::ProviderInstances,
    /// The `ckc --opt <none|speed>` backend level chosen for THIS compile
    /// ([`BackendOpt`]). Carried alongside the closure analysis because
    /// [`analyze_closure`] is the one chokepoint every freestanding emit path
    /// funnels through, so every emit site reads a single value here rather than
    /// threading the flag through each intermediate fn. A *backend* setting, not
    /// a lowering fact — it changes only the Cranelift `opt_level`, never the
    /// Floor IR the analysis feeds (owner ruling, 2026-07-18).
    opt: BackendOpt,
}

/// Run N2 effects + link + the intrinsic and provider collectors over the whole
/// loaded closure, so cross-module refs (a stdlib `Log` effect, a `StdoutLog`
/// provider's surface) bind for whichever entry the app declares.
fn analyze_closure(
    loaded: &LoadedProject,
    interner: &mut Interner,
    opt: BackendOpt,
) -> ClosureAnalysis {
    let effects = collect_project_effects(
        loaded.module_files().map(|f| ModuleSource {
            tree: &f.tree,
            src: &f.src,
        }),
        interner,
    );
    let asserts = assert_ops(&effects.table, interner);
    let lowered = compiler_lowered_ops(&effects.table, interner);
    let linked = link_project(
        loaded.module_files().map(|f| ModuleFile {
            tree: &f.tree,
            src: &f.src,
            role: file_role(f),
        }),
        interner,
    );
    let intrinsics = build_intrinsic_targets(loaded, &linked, interner);
    let reshape = build_intrinsic_reshape(loaded, &linked, interner);
    // The §2a desugar's actor-`provides` rows. Materialized ahead of the call
    // because a `ProviderSource` borrows its slice, one per page.
    let actor_provides = build_actor_provides(loaded);
    let providers = collect_project_providers(
        provider_sources(loaded, &actor_provides),
        &linked,
        &effects.table,
        interner,
    );
    let may_raise = raise::closure_may_raise(loaded, &linked, &effects.table, interner);
    let instances = crate::instances::ProviderInstances::build(loaded);
    ClosureAnalysis {
        instances,
        effects: effects.table,
        linked,
        intrinsics,
        reshape,
        provider_diags: providers.diagnostics,
        providers: providers.table,
        asserts,
        lowered,
        may_raise,
        opt,
    }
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
    opt: BackendOpt,
    matcher: &crate::literal_lex::ClaimMatcher<'_>,
    claims: &literal_claims::LiteralClaimTable,
) -> Result<frames::EmittedProgram, CompileError> {
    let mut interner = Interner::new();
    let analysis = analyze_closure(loaded, &mut interner, opt);
    let env_config = config::load_env_config(app_root, config::DEFAULT_ENV);
    // The run path injects the default stdlib and app-filters stdlib-internal
    // diagnostics, so a stdlib `Literal`-claim reconciliation is never surfaced
    // here — `None` skips the (heavy) capture-synthesis harness on every run.
    let tables = typecheck::typecheck_app_closure(
        loaded,
        app_root,
        None,
        &analysis.linked,
        &analysis.effects,
        typecheck::Surface::Run,
        &mut interner,
    )?;
    // The exotic-literal fold map (slice 8d-i·b): each app-owned `TypedLit` span →
    // its claimed `(TypeId, from_literal-folded bits)`, in THIS emit interner.
    // Empty when the app carries no claimed literal — then the lowering path is a
    // byte-identical no-op.
    let typed_bits =
        literal_claims::build_typed_literal_map(loaded, app_root, matcher, claims, &mut interner);

    // `try_emit_fn_main` borrows the whole loaded closure (for cross-module
    // provider lowering, FS3), so find the entry `fn main` file first, then emit
    // with the closure in hand. There is ONE entry shape (docs/bootstrap.md §1):
    // a bare `fn main`. The app's OWN `fn main` always wins — it is the program's
    // supervisor, and spawning an actor is nothing special (allocate the actor's
    // region, then run its `spawn` init slot — a plain `Module::Actor::spawn(…)`
    // static call, the slot-fn law). Only when an actor app declares NO `fn main`
    // of its own does the entry fall back to the stdlib `Bootstrap.ck`'s `fn
    // main` — the default supervisor that starts one actor and runs its
    // lifecycle. (Owner, 2026-07-22: "spinning up an actor by allocating its
    // memory is what a supervisor does, for any actor; `spawn` is just the init
    // we run after. Bootstrap must not hard-wire one actor.")
    let app_main = loaded
        .module_files()
        .find(|f| f.path.starts_with(app_root) && find_fn_main(&f.tree, &f.src).is_some());
    // Ruling #34 (2026-08-13): "entry (fn main or actor topology) is an entry,
    // not a topology class." A program that DECLARES instances boots them
    // before its entry whatever that entry's shape is, so an app with its own
    // `fn main` and a non-empty roster runs through `BootEntry.ck` — the shell
    // that starts the Supervisor, boots the roster, then CALLS that `fn main`.
    // Without a roster nothing changes: the app's own `fn main` still wins
    // outright, which is the opt-in law and what keeps every existing program
    // byte-identical.
    let boot_entry = (!loaded.roster.is_empty() && app_main.is_some())
        .then(|| entry_shell(loaded, "BootEntry"))
        .flatten();
    let entry = boot_entry.or(app_main).or_else(|| {
        app_declares_actor(loaded, app_root).then(|| entry_shell(loaded, "Bootstrap"))?
    });
    if let Some(f) = entry
        && let Some(emitted) = fn_main::try_emit_fn_main(
            f,
            loaded,
            &analysis,
            &env_config,
            &tables,
            &typed_bits,
            &mut interner,
        )?
    {
        return Ok(emitted);
    }
    Err(CompileError::NoMain(format!(
        "ckc: no `actor` or `fn main` declared in the app at `{}` to run",
        app_root.display()
    )))
}

/// The stdlib entry shell named `module`, if it is in the closure and declares
/// a `fn main`. The two shells (`Bootstrap`, `BootEntry`) are selected by name
/// exactly as `Bootstrap` always was — the entry convention `docs/bootstrap.md`
/// documents.
fn entry_shell<'a>(loaded: &'a LoadedProject, module: &str) -> Option<&'a LoadedFile> {
    loaded
        .module_files()
        .find(|f| f.module_name() == Some(module) && find_fn_main(&f.tree, &f.src).is_some())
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

/// Render what blocks this closure, or `None` if nothing does.
///
/// **The injected stdlib's own faults come first and alone.** A floor that does
/// not compile makes every diagnostic about the app either noise or a lie, so a
/// broken stdlib is reported as itself and the app is not reported on at all.
///
/// Takes the whole [`crate::load::ClosureLoad`] rather than just its app-owned
/// diagnostics **on purpose**: every compile-side entry point (`run`, `sizes`,
/// `--mem`, the recursion and query passes) funnels through here, and passing
/// the struct is what makes it impossible for a new one to check the app's
/// diagnostics while silently dropping the floor's.
///
/// Each file's spans index its own text, so the path is the render key per file
/// (not one shared file name).
pub(crate) fn render_closure_diagnostics(load: &crate::load::ClosureLoad) -> Option<String> {
    if let Some(rendered) =
        crate::load::render_stdlib_faults(&load.stdlib, crate::load::stderr_style(), None)
    {
        return Some(rendered);
    }
    let mut out = String::new();
    for file in &load.diagnostics {
        if file.diagnostics.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&crate::load::render_file_split(
            &file.diagnostics,
            &crate::load::display_path(&file.path),
            &file.src,
            &file.written_src,
            crate::load::stderr_style(),
        ));
    }
    (!out.is_empty()).then_some(out)
}

/// Whether an **app-owned** module of the loaded closure declared an `actor`
/// (the injected stdlib's own modules are skipped — the entry is the app's).
/// Read off the loader's `actors` names: the §2a desugar replaced the
/// keyword with its record + impl expansion at load, and the keyword is how
/// the compiler knows the actor boundary (`plan_actor_state.md` §2a).
fn app_declares_actor(loaded: &LoadedProject, app_root: &Path) -> bool {
    loaded
        .module_files()
        .filter(|f| f.path.starts_with(app_root))
        .any(|f| !f.actors.is_empty())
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

/// Build the six project-global type-check tables, folding the coherence /
/// trait / field-rule diagnostics into `diags` (the payload and receive-set
/// tables raise none of their own). A single-module project, so each builder
/// sees one page.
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
    // Trait methods first: the coherence key reads each trait's input positions
    // (`plan_traits §1a`) from this table to key an impl by its operand arity.
    let (trait_methods, trait_diags) =
        build_trait_methods(std::iter::once(page()), &linked.modules, interner);
    let glyph_methods = ck_cktest::standard_glyph_methods(interner);
    let (coherence, coherence_diags) = build_coherence_table(
        std::iter::once(page()),
        &linked.modules,
        &trait_methods,
        interner,
        &glyph_methods,
    );
    diags.extend(coherence_diags);
    diags.extend(trait_diags);
    // T-1b conformance (debt #36): impl method signatures vs their trait
    // declaration under the impl head's substitution (E0751).
    // A single-file compile has no injected stdlib matcher, so no `Literal`
    // claim is settled here — the reconciliation map is empty (strict `Captures`
    // comparison, the closure path owns the synthesis).
    diags.extend(check_impl_conformance(
        std::iter::once(page()),
        &linked.modules,
        &signatures,
        &trait_methods,
        interner,
        &glyph_methods,
        &std::collections::HashMap::new(),
    ));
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
        // The single-file path carries only one page; a cross-page size fold
        // (stdlib `Concat`/`Add`) does not arise, so an empty provider suffices.
        const_eval: ck_types::ConstEvalBodies::new(),
        field_types,
        payload_types,
        // The single-file path compiles no desugared multi-actor closure; the
        // routing seats are a loader-path (project) concern.
        type_seats: ck_types::SeatTypes::new(),
        seat_consts: std::collections::HashMap::new(),
        plex_seats: std::collections::HashMap::new(),
        plex: placement::ProgramPlex::default(),
    }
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
#[allow(clippy::too_many_arguments)] // the single-file entry's inputs are irreducible — the CST, its source, the module id, the link + resolution results, the type-check tables, the interner, and the `--opt` backend level.
fn emit_main(
    tree: &SyntaxNode,
    src: &str,
    module: ModuleId,
    linked: &LinkedProject,
    resolved: &ResolvedModule,
    tables: &Tables,
    interner: &mut Interner,
    opt: BackendOpt,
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
        &tables.const_eval,
        &tables.field_types,
        &tables.payload_types,
        &tables.type_seats,
        src,
        scope,
        interner,
        &mut typeck_diags,
    );
    if !typeck_diags.is_empty() {
        return Err(CompileError::FrontEnd(render_all(
            &typeck_diags,
            "main.ck",
            src,
        )));
    }
    let floor = lower_entry_body(&body, &types, src, interner)?;
    // FS8: the single-file entry emits freestanding like every other path. A
    // single file sees no closure, so the maps are empty; whether `main`
    // returns an `Int` (the exit code) is read off its lifted signature.
    let returns_int = ck_types::is_word_int_ty(&signature.ret, interner);
    emit_single_file_entry(&floor, src, returns_int, opt)
}

/// Lower a single-file entry body to Floor IR with the minimal driver-settled
/// inputs plus the values-V4 well-known `String`/`EmptyString` ids (so a `String`
/// `+` concat desugars and the two-word handle sizes/crosses by id). Split out of
/// [`emit_main`] for the R4 line cap.
fn lower_entry_body(
    body: &ck_hir::Body,
    types: &ck_types::TypeckResults,
    src: &str,
    interner: &ck_hir::Interner,
) -> Result<floor_ir::Body, CompileError> {
    ck_lower::lower_body_with(
        body,
        types,
        src,
        ck_lower::ListMethods::default(),
        &[],
        &ck_lower::VariantFacts::default(),
        (interner.string_id(), interner.list_id()),
        &ck_lower::GenericStamps::default(),
    )
    .map_err(CompileError::Lowering)
}

/// Emit a single-file `fn main`'s freestanding object: no closure, so every
/// codegen map is empty (split out of [`emit_main`] for the R4 line cap).
fn emit_single_file_entry(
    floor: &floor_ir::Body,
    src: &str,
    returns_int: bool,
    opt: BackendOpt,
) -> Result<Vec<u8>, CompileError> {
    // A single file declares no user fns, so the emit measures no frames.
    ck_codegen::emit_fn_main_object_freestanding(
        floor,
        src,
        &IntrinsicTargets::new(),
        &OpDispatch::default(),
        &[],
        AssertOps::default(),
        &ck_codegen::VariantTags::default(),
        &ck_codegen::MemTypes::new(),
        &IntrinsicReshape::new(),
        returns_int,
        None,
        opt,
    )
    .map(|emitted| emitted.bytes)
    .map_err(CompileError::Codegen)
}

/// Render one file's diagnostics against `path` and its source text `src`
/// (every span must index into `src`), in the driver's stderr style.
pub(super) fn render_all(diags: &[Diagnostic], path: &str, src: &str) -> String {
    render_file(diags, path, src, crate::load::stderr_style())
}
