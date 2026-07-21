//! **Receive-slot LOWERING** (`MA3c-1`, plan.md row 14c) — a declared
//! `receive<T>` slot COMPILES: its body is hoisted into a **handler fn** (the
//! `FS7a` spawn-body hoisting precedent) and the actor gets a per-actor
//! **tag → handler dispatch table**, the compiler-settled fact table the
//! MA3c-2 kernel reads to route a dequeued message ("the per-actor dispatch
//! is a tag → handler table" — `docs/decisions/decisions-scheduler-model.md` · "The
//! scheduler is an actor"). Everything rides EXISTING mechanisms — hoisted
//! user fns, `FuncAddr` + `CallIndirect` under an `IndirectSig` (LC7), fact
//! tables — the floor ISA stays pinned at 22.
//!
//! **The handler ABI — two words, `(state_region, msg_word)`:**
//!
//! - word 0 is the actor's **state region** — the actor's arena region
//!   base, READ since `MA3c-2a`: a state-field reference in the body
//!   lowers to a word `Load`/`Store` at the field's fixed offset off this
//!   word ([`super::state`]'s layout law — bytes 16, 24, … past the
//!   `Arena.ck` header words; the MA3c-2b kernel passes the actor's
//!   region, the state probe already does);
//! - word 1 is the **message word** — an `Int` value or a bare-variant tag
//!   (the `MA3a` single-word Mailbox slot bootstrap) — bound to the slot's
//!   declared binder.
//!
//! The binding rides the emitted-user-fn parameter convention (`E5`'s
//! `param_base`): the resolver binds a receive body's locals as
//! `[actor items…, sender, binder, lets…]`, so `param_base` = the `sender`
//! local's index puts the state-region word on `sender`'s slot (harmless —
//! a `sender` REFERENCE is a validated [`LowerError::ReceiveSender`], so
//! user code never reads the slot; the PASS reads it as the armed
//! [`ck_lower::StateFacts`] region local) and the message word exactly on
//! the binder's slot. The handler returns `Unit`, or — when the slot
//! declares `-> Int` — one word (the MA3c-2 kernel dispatch runs handlers
//! for effect and discards it; the declared-return channel is what the
//! synthetic gate observes).
//!
//! **The dispatch tag** is the slot's 0-based declaration index within its
//! actor — dense, deterministic, and per-actor-unique by the ONE-slot-per-
//! message-type law (E0737). A `send` is compile-time typed against the
//! target's receive set (`MA2c`), so MA3c-3's send lowering stamps the
//! target's tag statically; opaque-`sender` envelopes are MA4-codec
//! territory, named there.
//!
//! **Honest scope-outs** (each a real spanned [`LowerError`], never a
//! guess): a message type outside the one-word bootstrap
//! ([`LowerError::ReceiveMessage`] — MA4's codec), a destructuring binder
//! ([`LowerError::ReceivePattern`] — MA4), `sender` in a lowered body
//! ([`LowerError::ReceiveSender`] — MA3c-3's send slice; `stop()`/`self`
//! never reach lowering, they are honest front-end E0301s until their
//! slices), actor `const` / helper-`fn` reads ([`LowerError::ReceiveState`]
//! — narrowed at MA3c-2a: `state` FIELDS lower now, the remaining actor
//! items await a later slice), a declared return outside `Unit`/`Int`
//! ([`LowerError::ReceiveReturn`]).
//!
//! **The gate's window** ([`compile_receive_probe`]): no kernel exists to
//! dispatch yet (MA3c-2), so — the LC7 synthetic-driver precedent — the
//! probe compiles a real actor project through the REAL front-end +
//! hoisting path and emits a synthetic entry that `CallIndirect`s each
//! table entry's handler with a caller-chosen message word, summing the
//! returned words into the exit code. The probe is deliberately the
//! LC7-minimal composition (same-module callees + effect dispatch + mem
//! types; no arena install, no cross-module floor seed — the kernel slice
//! replaces it with the real dispatch loop).

use std::collections::HashSet;

use ck_codegen::MemTypes;
use ck_hir::{FnData, FnId, FnKind, Interner, LocalId, ModuleScope};
use ck_load::{LoadedFile, LoadedProject};
use ck_lower::LowerError;
use ck_lower::floor_ir::{
    Body, BodyBuilder, ConstVal, ExprKind, IndirectSig, LetBinding, ScalarBinOp, Stmt, StmtKind,
    Terminator,
};
use ck_lower::layout::ValueRepr;
use ck_resolve::{Resolution, ResolvedBody, ResolvedModule, resolve_module_bodies};
use ck_span::Span;
use ck_syntax::{ActorDecl, Pat, ReceiveSlot, classify_pat};
use ck_types::{Ty, display, lift_required_type_ref, receive_message_ty};

use crate::config;
use crate::user_fns::{DiscoveryCx, LoweredUserFn, collect_user_fns};

use super::cross_module::lower_cross_module_fns;
use super::fn_main::{collect_mem_types, cross_module_callees};
use super::mono::MonoTable;
use super::{CompileError, Tables, typecheck, user_fn_refs};

/// One `receive<T>` slot's row in the per-actor **dispatch table**: the
/// message tag (the slot's declaration index), the hoisted handler's
/// [`FnId`], the lifted message type, the handler's return (`Unit`, or `Int`
/// for a declared `-> Int` — the caller's `IndirectSig` must match), and the
/// slot's `<T>` source span (the anchor future diagnostics point at).
#[derive(Clone, Debug)]
pub struct ReceiveDispatchEntry {
    /// The dispatch tag — the slot's 0-based declaration index.
    pub tag: u32,
    /// The hoisted handler fn.
    pub handler: FnId,
    /// The declared `receive<T>` message type, lifted.
    pub message: Ty,
    /// The handler's return type (`Unit`, or one `Int` word).
    pub ret: Ty,
    /// The slot's `<T>` argument span.
    pub span: Span,
}

/// The per-actor **tag → handler dispatch table** — the `MA3c-1` fact table
/// the MA3c-2 kernel consumes (the [`ck_lower::SupervisorFacts`] /
/// [`ck_lower::VariantFacts`] driver-settled precedent: the driver builds
/// it from the declarations; downstream only reads). Entries are in
/// declaration order, so `entries[tag]` is the tag's row.
#[derive(Clone, Debug, Default)]
pub struct ReceiveDispatch {
    /// The table rows, in slot-declaration order (index == tag).
    pub entries: Vec<ReceiveDispatchEntry>,
}

/// One actor's hoisted receive handlers: the lowered handler fns (ready to
/// join the emitted user-fn set) paired with their dispatch table.
pub(super) struct HoistedReceives<'src> {
    /// The hoisted handler fns, one per well-formed `receive<T>` slot.
    pub(super) handlers: Vec<LoweredUserFn<'src>>,
    /// The tag → handler table over exactly those handlers.
    pub(super) dispatch: ReceiveDispatch,
}

/// The project-level context hoisting reads (bundled under the R4 argument
/// cap): the type tables, the armed seam facts, and the closure-global
/// may-raise set — the same inputs the spawn-body lowering threads.
pub(super) struct HoistCx<'a> {
    pub(super) tables: &'a Tables,
    pub(super) seam: super::SeamFacts,
    pub(super) may_raise: &'a HashSet<FnId>,
}

/// Hoist every `receive<T>` slot of `actor` into a handler fn (see the
/// module docs for the ABI) and settle its dispatch table. A slot the
/// parser/resolver already diagnosed as malformed (no body, no resolved
/// body) contributes nothing; every other rejection is a real spanned
/// [`LowerError`].
///
/// # Errors
/// [`CompileError`] for a slot outside the lowered frame (the module docs'
/// scope-outs) or a lowering/typing failure inside the handler body.
pub(super) fn hoist_receive_handlers<'src>(
    module: (&'src LoadedFile, &ModuleScope, &ResolvedModule),
    actor: ActorDecl<'_>,
    cx: &HoistCx<'_>,
    interner: &mut Interner,
) -> Result<HoistedReceives<'src>, CompileError> {
    let (f, scope, _) = module;
    let actor_name = actor
        .name()
        .map_or_else(|| "actor".to_owned(), |n| n.text(&f.src).to_owned());
    let item_count = actor_item_count(actor, &f.src);
    // MA3c-2a: the actor's validated state layout (offsets off the region
    // the ABI's first word carries) + the declared-type seeds the body
    // checker reads — state fields READ/WRITE inside a handler now.
    let layout = super::state::read_state_layout(actor, &f.src, scope, interner)?;
    let seeds = ck_types::actor_state_seeds(actor, &f.src, scope, interner);
    let mut handlers = Vec::new();
    let mut dispatch = ReceiveDispatch::default();
    for slot in actor.receive_slots() {
        let tag = u32::try_from(dispatch.entries.len()).unwrap_or(u32::MAX);
        let Some(hoisted) = hoist_one_slot(
            (module, slot),
            (&actor_name, tag, item_count),
            (&layout, &seeds),
            cx,
            interner,
        )?
        else {
            continue;
        };
        let (handler, entry) = hoisted;
        handlers.push(handler);
        dispatch.entries.push(entry);
    }
    Ok(HoistedReceives { handlers, dispatch })
}

/// Hoist ONE `receive<T>` slot: validate the one-word frame (message repr,
/// binder shape, declared return, body-local reach), type the body with its
/// seeded binders, lower it with the full seam facts (the spawn-body path's
/// composition), and mint the handler's [`FnId`]. `Ok(None)` for a slot the
/// front end already diagnosed (no body / no resolved body / no readable
/// `<T>`), mirroring the checker's skip.
fn hoist_one_slot<'src>(
    slot_in: (
        (&'src LoadedFile, &ModuleScope, &ResolvedModule),
        ReceiveSlot<'_>,
    ),
    identity: (&str, u32, usize),
    state: (&super::state::StateLayout, &[(Span, Ty)]),
    cx: &HoistCx<'_>,
    interner: &mut Interner,
) -> Result<Option<(LoweredUserFn<'src>, ReceiveDispatchEntry)>, CompileError> {
    let ((f, scope, resolved), slot) = slot_in;
    let (actor_name, tag, item_count) = identity;
    let (layout, state_seeds) = state;
    let Some(body_node) = slot.body() else {
        return Ok(None);
    };
    let Some(resolved_body) = resolved.slot_bodies.get(&body_node.span) else {
        return Ok(None);
    };
    let (message_ty, msg_span) = receive_message_ty(slot, &f.src, scope, interner);
    if !message_rides_one_word(&message_ty, interner) {
        return Err(super::lowering_failed(&LowerError::ReceiveMessage(
            msg_span,
        )));
    }
    validate_binder_pattern(slot)?;
    let ret = handler_ret(slot, (&f.src, scope), interner)?;
    let hir = ck_resolve::lower_body(body_node, resolved_body, &f.src, interner);
    validate_body_locals(
        &hir,
        resolved_body,
        (layout.fields.len(), item_count),
        interner,
    )?;
    let state_facts = handler_state_facts(layout, resolved_body, item_count);
    let body = lower_handler_floor(
        (f, scope, resolved),
        (&hir, slot, body_node, message_ty.clone()),
        (&state_facts, state_seeds),
        cx,
        interner,
    )?;
    let name = interner.intern(&format!("ck_receive_{actor_name}_{tag}"));
    let fn_id = interner.alloc_fn(FnData {
        name,
        span: body_node.span,
        kind: FnKind::Regular,
    });
    let handler = LoweredUserFn {
        fn_id,
        body,
        // The two-word ABI: the state-region word (an address rides an
        // `Int`-repr slot, the LC7 precedent), then the message word at the
        // declared message type (`Int` → i64 value; bare union → tag word).
        params: vec![ck_types::default_int_ty(interner), message_ty.clone()],
        ret: ret.clone(),
        src: &f.src,
        // Parameters bind from the `sender` local up (see the module docs):
        // param 0 (state region) on `sender`'s never-user-read slot — the
        // armed state facts read it as the region local (MA3c-2a) — param 1
        // (the message word) exactly on the binder's slot.
        param_base: u32::try_from(item_count).unwrap_or(u32::MAX),
    };
    let entry = ReceiveDispatchEntry {
        tag,
        handler: fn_id,
        message: message_ty,
        ret,
        span: msg_span,
    };
    Ok(Some((handler, entry)))
}

/// The `MA3c-2a` state facts for one hoisted handler: the handler reaches
/// the state region through its FIRST ABI word — bound on the `sender` slot
/// (`param_base` = the item count), so the region source is that local, and
/// state-field reads/writes lower to word Loads/Stores at the layout's
/// offsets. Split from [`hoist_one_slot`] under the R4 function-LoC cap.
fn handler_state_facts(
    layout: &super::state::StateLayout,
    resolved_body: &ResolvedBody,
    item_count: usize,
) -> ck_lower::StateFacts {
    super::state::state_facts_for(
        layout,
        resolved_body,
        ck_lower::StateRegion::Local(ck_hir::LocalId(
            u32::try_from(item_count).unwrap_or(u32::MAX),
        )),
    )
}

/// Type + lower one validated receive body to Floor IR: the seeded-binder
/// [`typecheck::receive_body_types`] re-check (LC1 — the exact HIR body
/// being lowered), the per-module raise facts, the per-body variant facts,
/// and [`ck_lower::lower_body_full`] with the full armed seam — the
/// spawn-body path's exact composition. Split from [`hoist_one_slot`] under
/// the R4 function-LoC cap.
fn lower_handler_floor(
    module: (&LoadedFile, &ModuleScope, &ResolvedModule),
    slot_body: (&ck_hir::Body, ReceiveSlot<'_>, &ck_syntax::SyntaxNode, Ty),
    state: (&ck_lower::StateFacts, &[(Span, Ty)]),
    cx: &HoistCx<'_>,
    interner: &mut Interner,
) -> Result<Body, CompileError> {
    let (f, scope, resolved) = module;
    let (hir, slot, body_node, message_ty) = slot_body;
    let (state_facts, state_seeds) = state;
    let Some(resolved_body) = resolved.slot_bodies.get(&body_node.span) else {
        return Err(CompileError::Codegen(
            "ckc: receive slot lost its resolved body between validation and lowering".into(),
        ));
    };
    let types = typecheck::receive_body_types(
        hir,
        body_node,
        slot.pattern(),
        message_ty,
        resolved_body,
        state_seeds,
        cx.tables,
        &f.src,
        scope,
        interner,
    );
    let raise_facts =
        super::raise::build_raise_facts(interner, &cx.tables.field_types, resolved, cx.may_raise);
    let variant_facts = super::maps::build_variant_facts(
        &f.tree,
        &f.src,
        scope,
        hir,
        interner,
        &cx.tables.payload_types,
    );
    let record_layouts = super::record_abi::build_abi_layouts(interner, cx.tables);
    // Operators B2 / debt #35: arm the resolved-method table so an
    // operator (now a `MethodCall`) / trait call in this body rewrites to
    // its `(ImplId, method) → FnId` `Call`, as the main path does.
    let method_impls =
        crate::compile::mono::method_impls_for_body(hir, &types, interner, cx.tables);
    ck_lower::lower_body_full(
        hir,
        &types,
        &f.src,
        ck_lower::ListMethods::default(),
        &[],
        &variant_facts,
        &record_layouts,
        (interner.string_id(), interner.empty_string_id()),
        &ck_lower::GenericStamps::default(),
        &method_impls,
        &raise_facts,
        cx.seam.arena,
        cx.seam.supervisor,
        cx.seam.test,
        cx.seam.loops,
        state_facts,
        cx.seam.scheduler,
    )
    .map_err(|e| super::lowering_failed(&e))
}

/// The number of actor-item locals the resolver binds BEFORE the ambient
/// `sender` in every slot body (`state` fields, actor-root `const`s, helper
/// `fn`s — `ck_resolve::actors::collect_actor_item_scope`'s order). Duplicate
/// item names are a front-end E0305, so post-gate the raw declaration count
/// equals the bound count. `src` threads through only because `helper_fns` now
/// reads names to exclude the de-keyworded `despawn` / `http` slots (a pure
/// arg pass; the count is identical to the pre-de-keyword model).
fn actor_item_count(actor: ActorDecl<'_>, src: &str) -> usize {
    let state = actor.state_block().map_or(0, |s| s.fields().count());
    state + actor.root_consts().count() + actor.helper_fns(src).count()
}

/// Whether `ty` rides ONE mailbox word this slice (the `MA3a` slot
/// bootstrap): an `Int`/`i64` value, one bare variant, or a union whose
/// EVERY member is a bare variant of an all-bare parent (a mixed union's
/// values are tagged-record frames — a frame pointer must not cross a
/// dispatch, send-is-serialize). Everything else is MA4-codec territory.
fn message_rides_one_word(ty: &Ty, interner: &Interner) -> bool {
    if ck_types::is_word_int_ty(ty, interner) {
        return true;
    }
    match ty {
        Ty::Nominal { id, args } if args.is_empty() => variant_of_all_bare_union(*id, interner),
        Ty::Union(members) => members.iter().all(|m| match m {
            Ty::Nominal { id, args } if args.is_empty() => variant_of_all_bare_union(*id, interner),
            _ => false,
        }),
        _ => false,
    }
}

/// Whether `id` names a variant whose parent union is ALL-BARE — the P2.3
/// one-tag-word repr. A variant of a mixed union is a frame (LC5), so even
/// its own payload-free members do not ride a word.
fn variant_of_all_bare_union(id: ck_hir::TypeId, interner: &Interner) -> bool {
    let Some(parent) = interner.variant_parent(id) else {
        return false;
    };
    interner
        .data_info(parent)
        .is_some_and(|info| info.variants.iter().all(|v| v.payload_arity == 0))
}

/// The binder must be a bare name or `_` — the one-word message has no
/// structure to destructure ([`LowerError::ReceivePattern`], MA4's codec).
/// A missing pattern node was already diagnosed by the parser.
fn validate_binder_pattern(slot: ReceiveSlot<'_>) -> Result<(), CompileError> {
    let Some(pattern) = slot.pattern() else {
        return Ok(());
    };
    match classify_pat(pattern) {
        Pat::Ident(_) | Pat::Wildcard => Ok(()),
        _ => Err(super::lowering_failed(&LowerError::ReceivePattern(
            pattern.span,
        ))),
    }
}

/// The hoisted handler's return type: `Unit` when the slot declares none,
/// else the declared type restricted to the one-word frame (`Unit` /
/// `Int` / `i64` — [`LowerError::ReceiveReturn`] otherwise; the kernel
/// dispatch discards results, and the synthetic gate reads the word).
fn handler_ret(
    slot: ReceiveSlot<'_>,
    module: (&str, &ModuleScope),
    interner: &mut Interner,
) -> Result<Ty, CompileError> {
    let (src, scope) = module;
    let Some(tref) = slot.return_type() else {
        return Ok(Ty::Unit);
    };
    let span = tref.node().span;
    let ty = lift_required_type_ref(tref, src, scope, interner, &[]);
    if matches!(ty, Ty::Unit) || ck_types::is_word_int_ty(&ty, interner) {
        return Ok(ty);
    }
    Err(super::lowering_failed(&LowerError::ReceiveReturn(span)))
}

/// Reject a body that reaches locals below the binder — EXCEPT the actor's
/// `state` fields, which lower since `MA3c-2a` (the resolver binds them
/// FIRST, so indices `< state_count` are exactly the state-field locals and
/// their references become word Loads/Stores off the state region). The
/// remaining actor items (an actor-root `const` / helper `fn` — index in
/// `state_count..item_count`) stay [`LowerError::ReceiveState`], and the
/// ambient `sender` (index == the item count) stays
/// [`LowerError::ReceiveSender`] (MA3c-3's send slice). Also asserts the
/// resolver's documented binding order (the `sender` local sits exactly at
/// the item count) so the ABI's `param_base` law can never silently drift.
fn validate_body_locals(
    hir: &ck_hir::Body,
    resolved_body: &ResolvedBody,
    counts: (usize, usize),
    interner: &mut Interner,
) -> Result<(), CompileError> {
    let (state_count, item_count) = counts;
    let sender_sym = interner.intern("sender");
    let sender_ok = resolved_body
        .locals
        .get(item_count)
        .is_some_and(|l| l.name == sender_sym);
    if !sender_ok {
        return Err(CompileError::Codegen(
            "ckc: receive-slot hoisting expected the ambient `sender` local at the \
             actor-item boundary (the resolver's documented binding order); the \
             receive ABI cannot be laid out"
                .into(),
        ));
    }
    let state_bound = u32::try_from(state_count).unwrap_or(u32::MAX);
    let sender_id = u32::try_from(item_count).unwrap_or(u32::MAX);
    for expr in hir.iter() {
        let ck_hir::ExprKind::Ref(ck_hir::Resolution::Local(LocalId(id))) = expr.kind else {
            continue;
        };
        if id < state_bound {
            continue; // a state field — lowers as a region word (MA3c-2a)
        }
        if id < sender_id {
            return Err(super::lowering_failed(&LowerError::ReceiveState(expr.span)));
        }
        if id == sender_id {
            return Err(super::lowering_failed(&LowerError::ReceiveSender(
                expr.span,
            )));
        }
    }
    Ok(())
}

// -- the MA3c-1 gate's probe --------------------------------------------------

/// One dispatch-table row of a [`ReceiveProbe`], rendered for assertion: the
/// tag, the message type's display form, the handler's minted symbol index
/// (distinct handlers ⇒ distinct indices), and whether the handler returns a
/// word into the probe's exit sum.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReceiveProbeEntry {
    /// The dispatch tag (the slot's declaration index).
    pub tag: u32,
    /// The lifted message type, rendered (`ck_types::display`).
    pub message: String,
    /// The handler's [`FnId`] index — identity, for distinctness assertions.
    pub handler: u32,
    /// Whether the handler returns one word (a declared `-> Int`).
    pub returns_word: bool,
}

/// The MA3c-1 gate's compile product: the freestanding object whose entry
/// dispatches each table row's handler with a caller-chosen message word,
/// plus the table summary the gate asserts against.
pub struct ReceiveProbe {
    /// The emitted freestanding object bytes (link with the crt, run in the
    /// container — the LC7 gate's chain).
    pub object: Vec<u8>,
    /// The dispatch-table summary, in tag order.
    pub table: Vec<ReceiveProbeEntry>,
}

/// Compile the app's entry actor's `receive<T>` slots through the REAL
/// front-end + hoisting path and emit the **dispatch probe**: a synthetic
/// entry (the LC7 synthetic-gate precedent — no kernel exists to dispatch
/// until MA3c-2) that, for each table row in tag order, `CallIndirect`s the
/// row's handler under the two-word ABI with `(0, words[tag])` — a
/// state-LESS stone, so word 0 is 0 and unread (a stateful actor's
/// dispatches ride [`super::state::compile_state_probe`]'s REAL region
/// instead) — and returns the
/// sum of the handlers' returned words as the exit code. Exact-value
/// routing: each fixture handler transforms its word differently, so a
/// wrong tag → handler pairing cannot reproduce the expected exit.
///
/// # Errors
/// [`CompileError`] for front-end/type diagnostics, a recursion-rule
/// violation, an actor with no hoistable `receive` slot, a `words` length
/// differing from the table, or any hoisting/codegen failure.
pub fn compile_receive_probe(
    app_root: &std::path::Path,
    stdlib_root: &std::path::Path,
    words: &[i64],
) -> Result<ReceiveProbe, CompileError> {
    let crate::load::ClosureLoad {
        loaded,
        diagnostics,
    } = crate::load::closure_load(app_root, stdlib_root);
    if let Some(rendered) = super::render_closure_diagnostics(&diagnostics) {
        return Err(CompileError::FrontEnd(rendered));
    }
    if let Some(rendered) =
        super::recursion::analyze_app_recursion(app_root, stdlib_root, None)?.rendered
    {
        return Err(CompileError::FrontEnd(rendered));
    }
    let mut interner = Interner::new();
    // The receive probe is a driver-internal fixture (test-only), not a user
    // `ckc run`/`test` — so it fixes the backend level at the validated default
    // rather than plumbing a `--opt` flag it has no CLI to receive.
    let analysis =
        super::analyze_closure(&loaded, &mut interner, ck_codegen::BackendOpt::default());
    let tables = typecheck::typecheck_app_closure(
        &loaded,
        app_root,
        None,
        &analysis.linked,
        &analysis.effects,
        typecheck::Surface::Run,
        &mut interner,
    )?;
    for f in loaded.module_files() {
        if !f.path.starts_with(app_root) {
            continue;
        }
        let Some(actor) = super::first_actor_decl(&f.tree) else {
            continue;
        };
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
        return emit_probe(
            (f, scope, &resolved, actor),
            (&loaded, &analysis, &tables, app_root),
            words,
            &mut interner,
        );
    }
    Err(CompileError::NoMain(format!(
        "ckc: no `actor` declared in the app at `{}` to probe",
        app_root.display()
    )))
}

/// The probe's emit half: hoist the handlers, discover their same-module
/// callees, resolve effect dispatch over the whole set, and emit the
/// synthetic dispatch entry — the LC7-minimal composition (no arena
/// install, no cross-module floor seed; see the module docs).
fn emit_probe(
    module: (&LoadedFile, &ModuleScope, &ResolvedModule, ActorDecl<'_>),
    project: (
        &LoadedProject,
        &super::ClosureAnalysis,
        &Tables,
        &std::path::Path,
    ),
    words: &[i64],
    interner: &mut Interner,
) -> Result<ReceiveProbe, CompileError> {
    let (f, scope, resolved, actor) = module;
    let (loaded, analysis, tables, app_root) = project;
    let seam = super::supervisor::seam_facts(
        analysis,
        super::arena::arena_wiring(analysis, interner),
        interner,
    );
    let cx = HoistCx {
        tables,
        seam,
        may_raise: &analysis.may_raise,
    };
    let hoisted = hoist_receive_handlers((f, scope, resolved), actor, &cx, interner)?;
    if hoisted.dispatch.entries.is_empty() {
        return Err(CompileError::NoMain(
            "ckc: the entry actor declares no hoistable `receive<T>` slot to probe".into(),
        ));
    }
    if words.len() != hoisted.dispatch.entries.len() {
        return Err(CompileError::Codegen(format!(
            "ckc: the receive probe got {} message word(s) for {} dispatch-table entries",
            words.len(),
            hoisted.dispatch.entries.len()
        )));
    }
    let user_fns = probe_user_fns(
        (f, scope, resolved),
        hoisted.handlers,
        (analysis, tables),
        seam,
        interner,
    )?;
    let entry = probe_entry_body(&hoisted.dispatch, words, f.tree.span);
    let env_config = config::load_env_config(app_root, config::DEFAULT_ENV);
    let label = f.path.display().to_string();
    let dispatch_ops = super::resolve_dispatch(
        &entry,
        &user_fns,
        &analysis.providers,
        &env_config,
        interner,
        &label,
        &f.src,
        analysis.asserts,
    )?;
    let object = emit_probe_object(
        (f, scope),
        (&entry, &user_fns, &dispatch_ops),
        (loaded, analysis, tables),
        seam,
        interner,
    )?;
    let table = hoisted
        .dispatch
        .entries
        .iter()
        .map(|e| ReceiveProbeEntry {
            tag: e.tag,
            message: display(&e.message, interner).to_string(),
            handler: e.handler.0,
            returns_word: !matches!(e.ret, Ty::Unit),
        })
        .collect();
    Ok(ReceiveProbe { object, table })
}

/// The probe's codegen tail: FS4 mem-type widths over entry + user fns, the
/// FS3 cross-module fixpoint (Operators B2 / debt #35 — a handler's `m + 2` is
/// a `Call(Add::add)` to a stdlib operator impl, cross-module exactly as
/// `fn main` discovers its own; the same [`lower_cross_module_fns`] the state
/// probe runs), then the freestanding object. LC7-minimal deliberately — no
/// arena install (fixture handlers are pure), so cross-module discovery excludes
/// no arena wiring. Split from [`emit_probe`] under the R4 cap.
fn emit_probe_object(
    module: (&LoadedFile, &ModuleScope),
    lowered: (&Body, &[LoweredUserFn<'_>], &ck_codegen::OpDispatch),
    project: (&LoadedProject, &super::ClosureAnalysis, &Tables),
    seam: super::SeamFacts,
    interner: &mut Interner,
) -> Result<Vec<u8>, CompileError> {
    let (f, scope) = module;
    let (entry, user_fns, dispatch_ops) = lowered;
    let (loaded, analysis, tables) = project;
    let mut mem_types = MemTypes::new();
    let mem_bodies: Vec<(Option<FnId>, &Body)> = std::iter::once((None, entry))
        .chain(user_fns.iter().map(|u| (Some(u.fn_id), &u.body)))
        .collect();
    collect_mem_types(
        &f.tree,
        &f.src,
        scope,
        &mem_bodies,
        interner,
        (&tables.field_types, &f.path),
        &mut mem_types,
    )?;
    let mut mono = MonoTable::new();
    let floor_fns = lower_cross_module_fns(
        cross_module_callees(entry, user_fns, &[], (&analysis.intrinsics, None)),
        loaded,
        analysis,
        tables,
        interner,
        seam,
        &mut mem_types,
        &mut mono,
    )?;
    let mut all_fns = user_fn_refs(user_fns);
    all_fns.extend(user_fn_refs(&floor_fns));
    let variants = super::build_variant_tags(interner);
    ck_codegen::emit_fn_main_object_freestanding(
        entry,
        &f.src,
        &analysis.intrinsics,
        dispatch_ops,
        &all_fns,
        analysis.asserts,
        &variants,
        &mem_types,
        &analysis.reshape,
        true,
        None,
        analysis.opt,
    )
    .map_err(|e| CompileError::Codegen(format!("ckc: codegen failed: {e}")))
}

/// The probe's user-fn set: each handler's same-module callees discovered
/// exactly as the run path discovers the behavior's (deduped by [`FnId`]),
/// then the handlers themselves — so effect dispatch, mem types, and
/// emission walk one flat set. Split from [`emit_probe`] under the R4
/// function-LoC cap; `pub(super)` since `MA3c-2a` (the state probe feeds its
/// hoisted spawn body through the same composition).
pub(super) fn probe_user_fns<'src>(
    module: (&'src LoadedFile, &ModuleScope, &ResolvedModule),
    handlers: Vec<LoweredUserFn<'src>>,
    project: (&super::ClosureAnalysis, &Tables),
    seam: super::SeamFacts,
    interner: &mut Interner,
) -> Result<Vec<LoweredUserFn<'src>>, CompileError> {
    let (f, scope, resolved) = module;
    let (analysis, tables) = project;
    let discovery = DiscoveryCx {
        tree: &f.tree,
        src: &f.src,
        scope,
        resolved,
        intrinsics: &analysis.intrinsics,
        tables,
        seam,
        may_raise: &analysis.may_raise,
    };
    let mut mono = super::mono::MonoTable::new();
    let mut user_fns: Vec<LoweredUserFn<'_>> = Vec::new();
    for handler in &handlers {
        let discovered =
            collect_user_fns(&handler.body, &discovery, interner, &mut mono, Vec::new())?;
        for d in discovered {
            if !user_fns.iter().any(|u| u.fn_id == d.fn_id) {
                user_fns.push(d);
            }
        }
    }
    user_fns.extend(handlers);
    Ok(user_fns)
}

/// The synthetic probe entry (the LC7 shape, driver-constructed): for each
/// table row in tag order, bind
/// `let r_tag = CallIndirect(FuncAddr(handler), (Int, Int) -> Int?, [0, word])`
/// — the dispatch CARRIES THE MESSAGE WORD — then return the sum of the
/// bound words (a `Unit` handler is called for effect and contributes
/// nothing). Every node carries the slot's real `<T>` span (the projection
/// invariant: synthesized nodes inherit source spans).
fn probe_entry_body(dispatch: &ReceiveDispatch, words: &[i64], root_span: Span) -> Body {
    let mut b = BodyBuilder::new(root_span);
    let entry = b.entry();
    let mut bound: Vec<(LocalId, Span)> = Vec::new();
    for (e, &word) in dispatch.entries.iter().zip(words) {
        let span = e.span;
        let fn_ptr = b.alloc(ExprKind::FuncAddr { func: e.handler }, span);
        let region = b.alloc(ExprKind::Const(ConstVal::int_word(0)), span);
        let msg = b.alloc(ExprKind::Const(ConstVal::int_word(word)), span);
        let returns_word = !matches!(e.ret, Ty::Unit);
        let call = b.alloc(
            ExprKind::CallIndirect {
                fn_ptr,
                sig: IndirectSig {
                    params: vec![ValueRepr::Int, ValueRepr::Int],
                    ret: returns_word.then_some(ValueRepr::Int),
                },
                args: vec![region, msg],
            },
            span,
        );
        if returns_word {
            let local = LocalId(e.tag);
            b.push_stmt(
                entry,
                Stmt {
                    kind: StmtKind::Let {
                        binding: LetBinding::Simple(Some(local)),
                        value: call,
                    },
                    span,
                },
            );
            bound.push((local, span));
        } else {
            b.push_stmt(
                entry,
                Stmt {
                    kind: StmtKind::Expr(call),
                    span,
                },
            );
        }
    }
    let mut sum: Option<ck_lower::floor_ir::ExprId> = None;
    for (local, span) in bound {
        let read = b.alloc(ExprKind::Ref(Resolution::Local(local)), span);
        sum = Some(match sum {
            None => read,
            Some(acc) => b.alloc(
                ExprKind::ScalarOp {
                    op: ScalarBinOp::Add,
                    ty: ck_hir::LeafRepr::word_int(),
                    a: acc,
                    b: read,
                },
                span,
            ),
        });
    }
    b.terminate(entry, Terminator::Return(sum));
    b.finish()
}
