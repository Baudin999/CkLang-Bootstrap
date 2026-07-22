//! The **`receive<T>(pattern)` body checker** — `MA2c`'s seeded-binder entry.
//!
//! A receive body "resolver-walks but never type-checks" was the `MA2b`
//! scope-out; this module closes it. Structurally the entry is
//! [`check_slot_body`](crate::check_slot_body) (a slot has no `FnDecl` and no
//! lifted [`FnSignature`](crate::FnSignature), so the declared `-> Ret` tail
//! is not asserted), but the walk starts with two manifest seeds:
//!
//! - the **message binder** — the slot's declared `receive<T>` argument,
//!   lifted once by [`crate::receive_message_ty`] and seeded onto a bare-name
//!   pattern's local, so `receive<CounterMsg>(msg)` checks its body with
//!   `msg` at the declared message type;
//! - the **ambient `sender`** — the resolver's synthetic local, seeded as the
//!   opaque actor reference `Actor<_>` ("the actor that sent the current
//!   message … suitable for fire-and-forget replies", `docs/actors.md` ·
//!   "Inside any receive"), so `sender.send(count)` types.
//!
//! Free functions over the shared [`Walker`], the same split
//! [`crate::method_call`] / [`crate::actor_send`] use, so `check.rs` stays
//! under the R3 file cap.

use ck_diag::Diagnostic;
use ck_hir::{Body, LocalId};
use ck_resolve::ResolvedBody;
use ck_syntax::{Pat, SyntaxNode, classify_pat};

use crate::check::{TypeckResults, Walker};
use crate::check_util::local_for_span;
use crate::coherence::ProjectCoherenceTable;
use crate::fields::FieldTypeTable;
use crate::payload::PayloadTypeTable;
use crate::receive_set::ReceiveSetTable;
use crate::signature::SignatureTable;
use crate::trait_methods::TraitMethodTable;
use crate::{ActorTarget, Ty};

/// Type-check an actor's **`receive<T>(pattern)` slot body** — `MA2c`'s
/// seeded-binder checker entry. Structurally [`check_slot_body`] (a slot has
/// no `FnDecl` and no lifted signature, so the declared `-> Ret` tail is not
/// asserted), with two seeds applied before the walk:
///
/// - the **message binder**: a bare-name pattern's local is seeded with
///   `message_ty`, the slot's declared `receive<T>` argument lifted by
///   [`crate::receive_message_ty`] — so `receive<CounterMsg>(msg)` checks its
///   body with `msg: CounterMsg::Inc or CounterMsg::Report`. A `_` binds
///   nothing; a destructuring receive pattern leaves its binders at
///   [`Ty::Unknown`] (declared residue — the docs' receive surface is a bare
///   binder, and nothing in the corpus destructures a message yet);
/// - the **ambient `sender`**: the resolver's synthetic local, seeded as the
///   opaque actor reference `Actor<_>` (`docs/actors.md` · "Inside any
///   receive") so a fire-and-forget reply (`sender.send(count)`) types.
#[allow(clippy::too_many_arguments)]
// Reason: mirrors `check_slot_body`'s irreducible input set plus the two
// receive-specific seeds (the message type and the pattern CST to seed from)
// and the MA3c-2a state seeds.
pub fn check_receive_body(
    body: &Body,
    body_cst: Option<&SyntaxNode>,
    pattern_cst: Option<&SyntaxNode>,
    message_ty: Ty,
    resolved: &ResolvedBody,
    state_seeds: &[(ck_span::Span, Ty)],
    signatures: &SignatureTable,
    coherence: &ProjectCoherenceTable,
    trait_methods: &TraitMethodTable,
    const_eval: &crate::ConstEvalBodies,
    field_types: &FieldTypeTable,
    payload_types: &PayloadTypeTable,
    receive_sets: &ReceiveSetTable,
    src: &str,
    scope: &ck_hir::ModuleScope,
    interner: &mut ck_hir::Interner,
    diagnostics: &mut Vec<Diagnostic>,
) -> TypeckResults {
    let root_span = body.expr(body.root()).span;
    let mut cx = Walker::new(
        body,
        body_cst,
        resolved,
        signatures,
        coherence,
        trait_methods,
        const_eval,
        field_types,
        payload_types,
        receive_sets,
        scope,
        &[],
        &[],
        Ty::Unknown,
        root_span,
        src,
        interner,
        diagnostics,
    );
    // MA3c-2a: the actor's state fields read at their DECLARED types inside
    // the receive body — seeded before the ambient binders (distinct locals,
    // so order is cosmetic).
    crate::actor_state::seed_state_fields(&cx.resolved.locals, &mut cx.results, state_seeds);
    seed_receive_binders(&mut cx, pattern_cst, message_ty);
    cx.synth(body.root());
    cx.results
}

/// The ambient terminate binder's spelling — the resolver binds it
/// synthetically into every `receive` body ("`stop()` — terminate the actor",
/// `docs/actors.md` · "Inside any receive"), and [`seed_receive_binders`]
/// seeds it as the zero-arg `-> Unit` callee below.
const STOP_BINDER: &str = "stop";

/// Seed a `receive` body's ambient binders (`MA2c` —
/// [`check_receive_body`]'s pre-walk step): the message binder from the
/// slot's declared `receive<T>` type (bare-name patterns only — the
/// documented receive surface), the resolver's synthetic `sender` local as
/// the opaque actor reference `Actor<_>`, and its synthetic `stop` local as
/// the zero-arg `-> Unit` callee (`stop()` — terminate the actor; a no-op
/// evaluating to `Unit` with no scheduler yet). Each ambient seed keys on the
/// **first** local of that name: the resolver binds it before the pattern and
/// the body, so any user re-binding (`let sender = …`) allocates a later local
/// and overwrites its own type when its `let` is walked.
fn seed_receive_binders(cx: &mut Walker<'_>, pattern_cst: Option<&SyntaxNode>, message_ty: Ty) {
    let sender_sym = cx.interner.intern(crate::actor_send::SENDER_BINDER);
    if let Some(idx) = cx.resolved.locals.iter().position(|l| l.name == sender_sym) {
        let id = LocalId(u32::try_from(idx).expect("ck_types: LocalId fits in u32"));
        cx.results.locals.insert(id, Ty::Actor(ActorTarget::Opaque));
    }
    let stop_sym = cx.interner.intern(STOP_BINDER);
    if let Some(idx) = cx.resolved.locals.iter().position(|l| l.name == stop_sym) {
        let id = LocalId(u32::try_from(idx).expect("ck_types: LocalId fits in u32"));
        cx.results.locals.insert(id, Ty::func(Vec::new(), Ty::Unit));
    }
    if let Some(pattern) = pattern_cst
        && let Pat::Ident(p) = classify_pat(pattern)
        && let Some(name) = p.name()
        && let Some(local_id) = local_for_span(&cx.resolved.locals, name.span)
    {
        cx.results.locals.insert(local_id, message_ty);
    }
}
