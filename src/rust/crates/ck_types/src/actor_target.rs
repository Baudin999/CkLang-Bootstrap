//! The [`ActorTarget`] — which actor a `send` through an [`Actor`](crate::Ty::Actor)
//! reference is checked against.

use ck_hir::ActorId;

/// The target of a [`Ty::Actor`](crate::Ty::Actor) reference — which actor's
/// receive set a `send` through this reference is checked against (`MA2c`).
///
/// Manifest-only, like everything in this checker: a
/// [`Declared`](ActorTarget::Declared) target comes from a type annotation
/// naming an actor (`w: World` — the mock-as-parameter surface counter/snake
/// write), and the [`Opaque`](ActorTarget::Opaque) target is the ambient
/// `sender` inside a `receive` body ("the actor that sent the current message,
/// as an opaque `Actor<_>` suitable for fire-and-forget replies" —
/// `docs/actors.md` · "Inside any receive"). Nothing is ever inferred; there
/// is no subtyping between the two (an `Actor<_>` is not an `Actor<T>`).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum ActorTarget {
    /// `Actor<Counter>` — a reference to the declared actor; `send` checks the
    /// message against that actor's receive set (E0736 on a miss).
    Declared(ActorId),
    /// `Actor<_>` — the ambient `sender`. Which actor it names is a runtime
    /// fact, so a send through it is fire-and-forget: unchecked by design
    /// ("for typed reply, embed the reply channel in the message").
    Opaque,
}
