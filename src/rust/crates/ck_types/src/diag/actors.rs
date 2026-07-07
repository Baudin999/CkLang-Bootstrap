//! Diagnostic builders for the **actor-messaging** codes (`MA2c`'s E0736
//! send check, `MA3c-1`'s E0737 receive-slot uniqueness) — split out of
//! [`super`] (the E07xx builder module) to keep it under architectural rule
//! R3's file line-count cap. Same shape discipline as the parent: types in
//! display form, primary + secondary spans matching the documented template.

use ck_diag::Diagnostic;
use ck_hir::Interner;
use ck_span::Span;

use crate::Ty;
use crate::check_util::render_ty;

/// **E0736** — a `send` whose message type is in no `receive` set of the
/// target actor (`MA2c`). "The runtime routes incoming messages by type … If an
/// actor tries to send a message of a type the target does not handle, that is
/// a compile error" (`docs/actors.md` · "Multi-typed receive"). Primary span
/// on the message argument; the secondary label anchors the actor's
/// declaration, where the missing `receive<T>` slot would be added.
#[must_use]
pub fn e0736(
    actor_name: &str,
    msg_ty: &Ty,
    primary: Span,
    actor_decl: Span,
    interner: &Interner,
) -> Diagnostic {
    Diagnostic::error(
        "E0736",
        format!(
            "actor `{actor_name}` declares no `receive` accepting `{ty}`",
            ty = render_ty(msg_ty, interner),
        ),
        primary,
    )
    .with_label(
        actor_decl,
        format!("actor `{actor_name}` declared here — none of its `receive<T>` slots accepts this message"),
    )
}

/// **E0737** — an actor declares more than one `receive` slot for the same
/// message type (`MA3c-1`). "Receive has ONE unique slot per message type; an
/// actor may declare multiple receive slots. The per-actor dispatch is a
/// tag → handler table" (`docs/decisions/decisions-scheduler-model.md` · "The scheduler is
/// an actor") — a second slot for one type would leave the table with two
/// handlers for one tag. Primary span on the duplicate slot's `<T>` argument;
/// the secondary label anchors the first slot's `<T>`, where the one handler
/// for this type already lives.
#[must_use]
pub fn e0737(
    actor_name: &str,
    msg_ty: &Ty,
    duplicate: Span,
    first: Span,
    interner: &Interner,
) -> Diagnostic {
    Diagnostic::error(
        "E0737",
        format!(
            "actor `{actor_name}` declares more than one `receive` for `{ty}` \
             — one receive slot per message type (the dispatch is a tag \u{2192} handler table)",
            ty = render_ty(msg_ty, interner),
        ),
        duplicate,
    )
    .with_label(
        first,
        format!(
            "the first `receive` accepting `{ty}` is declared here",
            ty = render_ty(msg_ty, interner)
        ),
    )
}

/// **E0738** — a `<Actor>::spawn(args)` whose target is not a declared `actor`
/// (the `<Actor>::spawn()` front end). Only a declared `actor` can be brought
/// to life by `spawn` — "the source-level call site is `<Actor>::spawn(args)`"
/// ([actors.md · spawn](../../../../docs/actors.md#spawn)); a `record` / `data`
/// / primitive / unknown target has no `spawn` slot to run. Primary span on the
/// target path; the optional secondary anchors the target's declaration (when
/// it names a declared-but-non-actor type — absent for an unknown name).
#[must_use]
pub fn e0738(target_name: &str, primary: Span, decl: Option<Span>) -> Diagnostic {
    let diag = Diagnostic::error(
        "E0738",
        format!(
            "`{target_name}` is not an actor — `<Actor>::spawn()` requires a \
             declared `actor` target"
        ),
        primary,
    );
    match decl {
        Some(span) => diag.with_label(
            span,
            format!("`{target_name}` is declared here, but it is not an `actor`"),
        ),
        None => diag,
    }
}
