//! Actor **state-field seeds** (`MA3c-2a`) — the manifest types an actor's
//! `state { field: T = default, … }` block declares, lifted once per actor
//! and seeded onto the per-actor item-scope locals before a slot body walks.
//!
//! `docs/actors.md` · "State": inside the actor, a state field is read by
//! bare name; plan.md §5: the field's DECLARED type is the manifest source —
//! so a `spawn` / `receive` body types `count` as its declared `Int`, never
//! the fail-soft `Unknown` an unseeded item-scope local used to get. The
//! resolver binds each field's local at the field's *name-token span*
//! ([`ck_resolve`]'s actor item scope), so seeding is a span-keyed lookup —
//! the same mechanism parameter and receive-binder seeding use
//! ([`crate::check_util::local_for_span`]).
//!
//! Only the *internal* (inside-the-actor) read is typed here; a state read
//! off an actor REFERENCE stays the declared `MA2c` gap (mock typing's
//! slice). Width/default validation is the LOWERING's job — the seed lifts
//! whatever type the field declares (a wide field types honestly and is
//! rejected at its store/load site, never here).

use ck_hir::{Interner, ModuleScope};
use ck_resolve::LocalData;
use ck_span::Span;
use ck_syntax::ActorDecl;

use crate::check::TypeckResults;
use crate::check_util::local_for_span;
use crate::{Ty, lift_required_type_ref};

/// Lift each `state` field's declared type, keyed by the field's name-token
/// span (the span the resolver bound its item-scope local at). Empty for an
/// actor with no `state` block. A malformed field (no name / no type — the
/// parser already diagnosed it) contributes nothing.
#[must_use]
pub fn actor_state_seeds(
    actor: ActorDecl<'_>,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
) -> Vec<(Span, Ty)> {
    let Some(state) = actor.state_block() else {
        return Vec::new();
    };
    let mut seeds = Vec::new();
    for field in state.fields() {
        let Some(name) = field.name() else { continue };
        let Some(tref) = field.ty() else { continue };
        let ty = lift_required_type_ref(tref, src, scope, interner, &[]);
        seeds.push((name.span, ty));
    }
    seeds
}

/// Seed each `(name-span, declared type)` pair onto the body's local table —
/// the pre-walk step [`crate::check_slot_body`] / [`crate::check_receive_body`]
/// run so bare state-field reads synthesize their declared types. A span with
/// no local in this body (a field the resolver dropped as an E0305 duplicate)
/// seeds nothing.
pub(crate) fn seed_state_fields(
    locals: &[LocalData],
    results: &mut TypeckResults,
    seeds: &[(Span, Ty)],
) {
    for (span, ty) in seeds {
        if let Some(id) = local_for_span(locals, *span) {
            results.locals.insert(id, ty.clone());
            // An actor `state` field is the canonical `with mut` target (the
            // actor is the only mutable persistent state — `docs/actors.md` ·
            // "State"), so it joins the mutable-target set alongside `let mut`
            // locals. This keeps `count with mut count + 1` admitted while a
            // plain `let` local is rejected (E0746).
            results.mut_locals.insert(id);
        }
    }
}
