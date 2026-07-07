//! The project-global **spawn-signature table** — the `<Actor>::spawn(args)`
//! expression's arg-check substrate.
//!
//! A spawn expression brings an actor instance to life; its arguments must
//! match the target actor's `spawn` slot parameters
//! ([actors.md · spawn](../../../../docs/actors.md#spawn)). This module
//! front-loads the per-actor `spawn`-slot parameter lift that makes that check
//! possible: one pass over every actor declaration reads its `spawn` slot's
//! typed parameters off the CST and lifts each into a [`Ty`], keyed by the
//! actor's [`ActorId`] — the same driver-threaded builder shape as
//! [`crate::build_receive_sets`]. The spawn arm of the body walk
//! ([`crate::actor_spawn`]) then checks the call's arguments against the
//! target's parameter list (arity via **E0701**, per-argument type via the
//! shared call-arg machinery, **E0702**).
//!
//! Manifest-only, synthesis-only (plan.md §5): every parameter type comes off
//! a declared `spawn(…)` signature; nothing is inferred. A parameter the lift
//! cannot pin is stored as [`Ty::Unknown`], which the argument check absorbs
//! (the fail-soft no-cascade discipline the receive-set lift already applies).

use std::collections::HashMap;

use ck_hir::{ActorId, Interner, ItemRef, ModuleScope};
use ck_resolve::ProjectModuleTable;
use ck_span::Span;
use ck_syntax::{ActorDecl, DeclHead, child_nodes};

use crate::Ty;
use crate::lift::lift_type_ref;

/// One actor's `spawn` slot signature: the parameter types in declaration
/// order and the slot's source span (the "declared here" anchor for an arity
/// / argument mismatch on a `<Actor>::spawn(args)` call).
#[derive(Clone, Debug)]
pub struct SpawnSig {
    /// The `spawn` slot's parameter types, in declaration order
    /// ([`Ty::Unknown`] for a parameter the lift cannot pin — the argument
    /// check absorbs it).
    pub params: Vec<Ty>,
    /// The `spawn` slot's source span — the secondary "declared here" label
    /// for an argument / arity mismatch, and the arity-error anchor.
    pub decl_span: Span,
}

/// The project-global spawn-signature table: each declared actor's lifted
/// `spawn`-slot parameter list, keyed by [`ActorId`]. Read-only after
/// [`build_spawn_sigs`]; the spawn arm of the body walk looks up.
#[derive(Default, Debug)]
pub struct SpawnSigTable {
    sigs: HashMap<ActorId, SpawnSig>,
}

impl SpawnSigTable {
    /// A fresh, empty table.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The `spawn` signature declared by `actor`, if the actor declares a
    /// `spawn` slot. `None` for an actor with no `spawn` slot — the caller
    /// then treats the spawn as taking no arguments (a zero-param slot).
    #[must_use]
    pub fn get(&self, actor: ActorId) -> Option<&SpawnSig> {
        self.sigs.get(&actor)
    }

    /// Number of actors with a cached `spawn` signature.
    #[must_use]
    pub fn len(&self) -> usize {
        self.sigs.len()
    }

    /// Whether no actor contributed a `spawn` signature.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.sigs.is_empty()
    }
}

/// Lift every actor's `spawn`-slot parameter types into a [`SpawnSigTable`].
/// Mirrors [`crate::build_receive_sets`]: one pass over all pages, each actor's
/// `spawn` slot lifted against its own module scope.
#[must_use]
pub fn build_spawn_sigs<'a>(
    pages: impl IntoIterator<Item = crate::signature::ParsedModule<'a>>,
    project: &ProjectModuleTable,
    interner: &mut Interner,
) -> SpawnSigTable {
    let mut table = SpawnSigTable::new();
    for page in pages {
        let Some(scope) = project.scope(page.module) else {
            continue;
        };
        for node in child_nodes(page.tree) {
            if let Some(DeclHead::Actor(actor)) = DeclHead::from_node(node) {
                collect_actor_spawn_sig(actor, page.src, scope, interner, &mut table);
            }
        }
    }
    table
}

/// Collect one actor's `spawn` signature: resolve the actor's own [`ActorId`]
/// through module scope, then lift its (first, per E0306-unique) `spawn` slot's
/// parameter types. An actor with no `spawn` slot contributes no entry.
fn collect_actor_spawn_sig(
    actor: ActorDecl<'_>,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
    table: &mut SpawnSigTable,
) {
    let Some(actor_id) = actor_id_of(actor, src, scope, interner) else {
        return;
    };
    let Some(slot) = actor.spawn_slots().next() else {
        return;
    };
    let params: Vec<Ty> = slot
        .params()
        .map(|p| lift_type_ref(p.ty(), src, scope, interner, &[]))
        .collect();
    table.sigs.insert(
        actor_id,
        SpawnSig {
            params,
            decl_span: slot.node().span,
        },
    );
}

/// Resolve an actor declaration's own [`ActorId`] through module scope. `None`
/// for a malformed / unresolved name (fail-soft, the receive-set convention).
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
