//! The project-global **receive-set table** — `MA2c`'s send-check substrate.
//!
//! "If an actor tries to send a message of a type the target does not handle,
//! that is a compile error" (`docs/actors.md` · "Multi-typed receive"). This
//! module front-loads the per-actor message-type lift that makes the check
//! possible: one pass over every actor declaration reads each `receive<T>`
//! slot's generic argument off the CST and lifts it into a [`Ty`], keyed by
//! the actor's [`ActorId`] — the same driver-threaded builder shape as
//! [`crate::build_payload_types`]. The `.send` arm of the method-call walk
//! ([`crate::actor_send`]) then asks: is the message's synthesized type
//! assignable to **any** entry of the target actor's set? A miss is **E0736**.
//!
//! Manifest-only, synthesis-only (plan.md §5): every entry comes off a
//! declared `receive<T>` argument; nothing is inferred or solved. An entry
//! the lift cannot pin (a cross-module type path, a spelling outside the
//! lift's surface) is stored as [`Ty::Unknown`] — the send check then skips
//! that actor entirely (absence cannot be proven against an unknown entry),
//! the standard fail-soft no-cascade discipline.

use std::collections::HashMap;

use ck_diag::Diagnostic;
use ck_hir::{ActorId, Interner, ItemRef, ModuleScope};
use ck_resolve::ProjectModuleTable;
use ck_span::Span;
use ck_syntax::{ActorDecl, DeclHead, ReceiveSlot, SyntaxChild, TypeRef, child_nodes};

use crate::Ty;
use crate::diag::e0737;
use crate::lift::lift_required_type_ref;

/// One `receive<T>` slot's contribution to its actor's receive set: the lifted
/// message type and the source span of the `<T>` argument (the declaration
/// anchor a future "declared here" label points at).
#[derive(Clone, Debug)]
pub struct ReceiveEntry {
    /// The lifted message type ([`Ty::Unknown`] when the lift cannot pin it —
    /// the send check skips the whole set in that case).
    pub ty: Ty,
    /// The `<T>` argument's source span.
    pub span: Span,
    /// The minted `receive` slot [`FnId`] this entry's message type dispatches
    /// to — the message-type → handler join `mailbox.send(msg)` routes on (a
    /// multi-typed actor picks the entry whose `ty` accepts the sent message,
    /// then calls this handler). `None` when the slot minted no `FnId` (a
    /// malformed slot, already diagnosed).
    pub handler: Option<ck_hir::FnId>,
}

/// The project-global receive-set table: each declared actor's lifted
/// `receive<T>` message types, keyed by [`ActorId`]. Read-only after
/// [`build_receive_sets`]; the `.send` method-call arm looks up.
#[derive(Default, Debug)]
pub struct ReceiveSetTable {
    sets: HashMap<ActorId, Vec<ReceiveEntry>>,
}

impl ReceiveSetTable {
    /// A fresh, empty table.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The receive set declared by `actor` — empty (not absent) for an actor
    /// with no `receive` slot, so "declares no receive accepting `T`" and
    /// "declares no receive at all" read through one surface.
    #[must_use]
    pub fn entries(&self, actor: ActorId) -> &[ReceiveEntry] {
        self.sets.get(&actor).map_or(&[], Vec::as_slice)
    }

    /// Number of actors with at least one cached `receive` entry.
    #[must_use]
    pub fn len(&self) -> usize {
        self.sets.len()
    }

    /// Whether no actor contributed a `receive` entry.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.sets.is_empty()
    }
}

/// Lift every actor's `receive<T>` message types into a [`ReceiveSetTable`].
/// Mirrors [`crate::build_payload_types`]: one pass over all pages, each
/// actor's slots lifted against its own module scope.
#[must_use]
pub fn build_receive_sets<'a>(
    pages: impl IntoIterator<Item = crate::signature::ParsedModule<'a>>,
    project: &ProjectModuleTable,
    interner: &mut Interner,
) -> ReceiveSetTable {
    let mut table = ReceiveSetTable::new();
    for page in pages {
        let Some(scope) = project.scope(page.module) else {
            continue;
        };
        for node in child_nodes(page.tree) {
            if let Some(DeclHead::Actor(actor)) = DeclHead::from_node(node) {
                collect_actor_receive_set(actor, page.src, scope, interner, &mut table);
            }
        }
    }
    table
}

/// Collect one actor's receive set: resolve the actor's own [`ActorId`]
/// through module scope, then lift each `receive<T>` slot's message type.
fn collect_actor_receive_set(
    actor: ActorDecl<'_>,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
    table: &mut ReceiveSetTable,
) {
    let Some(actor_id) = actor_id_of(actor, src, scope, interner) else {
        return;
    };
    for slot in actor.receive_slots() {
        let (ty, span) = receive_message_ty(slot, src, scope, interner);
        // The slot's minted handler `FnId`, keyed by its `receive` keyword span
        // (the per-slot identity the resolver registered — `mailbox.send` routes
        // the sent message type onto it).
        let handler = slot.key_span().and_then(|k| interner.slot_fn(k));
        table
            .sets
            .entry(actor_id)
            .or_default()
            .push(ReceiveEntry { ty, span, handler });
    }
}

/// Lift one `receive<T>` slot's declared message type: the first type
/// reference inside its `<…>` argument list, lifted with no generic binders in
/// scope (a receive slot declares none). Returns the lifted [`Ty`] and the
/// argument's span. A slot with no readable argument (malformed, already
/// diagnosed by the parser) fail-softs to `(Unknown, slot span)`.
///
/// Shared surface: the [`build_receive_sets`] builder reads it per slot, and
/// the driver's receive-body checking reads it again to seed the message
/// binder — one lift, so the send check and the binder type can never
/// disagree about what a slot accepts.
#[must_use]
pub fn receive_message_ty(
    slot: ReceiveSlot<'_>,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
) -> (Ty, Span) {
    let Some(args) = slot.generic_args() else {
        return (Ty::Unknown, slot.node().span);
    };
    let type_ref = args.children.iter().find_map(|child| match child {
        SyntaxChild::Node(n) => TypeRef::from_node(n.as_ref()),
        SyntaxChild::Token(_) => None,
    });
    match type_ref {
        Some(tref) => {
            let span = tref.node().span;
            (
                lift_required_type_ref(tref, src, scope, interner, &[]),
                span,
            )
        }
        None => (Ty::Unknown, args.span),
    }
}

/// Enforce the ONE-slot-per-message-type law over one actor's `receive`
/// slots (`MA3c-1`, **E0737**): "Receive has ONE unique slot per message
/// type; an actor may declare multiple receive slots. The per-actor dispatch
/// is a tag → handler table" (`docs/decisions/decisions-scheduler-model.md` · "The
/// scheduler is an actor") — a second slot for one type would leave that
/// table with two handlers for one tag. Lifted message types compare
/// structurally ([`Ty`]'s equality — the same identity the send check uses);
/// a slot the lift cannot pin ([`Ty::Unknown`]) is skipped: a duplicate
/// cannot be proven against an unknown entry (the fail-soft no-cascade
/// discipline [`build_receive_sets`] already applies).
pub fn check_receive_slot_uniqueness(
    actor: ActorDecl<'_>,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let Some(name_tok) = actor.name() else {
        return;
    };
    let actor_name = name_tok.text(src).to_owned();
    let mut seen: Vec<(Ty, Span)> = Vec::new();
    for slot in actor.receive_slots() {
        let (ty, span) = receive_message_ty(slot, src, scope, interner);
        if matches!(ty, Ty::Unknown) {
            continue;
        }
        if let Some((_, first)) = seen.iter().find(|(seen_ty, _)| *seen_ty == ty) {
            diagnostics.push(e0737(&actor_name, &ty, span, *first, interner));
        } else {
            seen.push((ty, span));
        }
    }
}

/// Resolve an actor declaration's own [`ActorId`] through module scope. `None`
/// for a malformed / unresolved name (fail-soft, the [`crate::payload`]
/// `data_parent` convention).
fn actor_id_of(
    actor: ActorDecl<'_>,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
) -> Option<ActorId> {
    let sym = interner.intern(actor.name()?.text(src));
    match scope.lookup(sym)?.item {
        ItemRef::Actor(id) => Some(id),
        _ => None,
    }
}
