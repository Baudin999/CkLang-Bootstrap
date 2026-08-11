//! The desugar's cross-slot checks that need more than one `receive` at a
//! time to answer: **E0737** (a duplicate `receive<T>`, same-page) and the
//! [`SendSite`] record **E0736** settles from, once every page of the
//! closure has loaded (`ck_load::loader::check_unhandled_sends`). Split from
//! `desugar.rs` for the R3 file-LoC cap.

use ck_diag::Diagnostic;
use ck_span::Span;

use super::ReceiveParts;

/// One recognized `<target>.send(<payload>)` call the §2a rewrite routed: the
/// target module — by the messages-live-beside-their-actor convention
/// (`counter`'s `Counter.ck`: "They live in the actor's own page … because
/// the §2a desugar generates the module-level routing fns … cross-module"),
/// this IS the receiving actor's own module — and the message leaf
/// [`send_payload_head`](super::rewrite) resolved from the payload's
/// qualified head, plus that payload's byte range in the page's WRITTEN
/// (pre-desugar) text.
///
/// This page's own desugar pass has no view of a DIFFERENT page's
/// `receive<T>` slots, so it cannot check the send here — it can only
/// RECORD what it resolved, the same "mark now, the driver settles" channel
/// [`super::TypeSeat`] / [`super::WidthSeat`] already ride. **E0736** is
/// settled once the whole project closure has loaded and every actor's
/// receive set ([`super::MailboxSpec::message`]) is known
/// (`ck_load::loader::check_unhandled_sends`).
#[derive(Debug, Clone)]
pub struct SendSite {
    /// The target module — the receiving actor's name.
    pub module: String,
    /// The message type's leaf name (`Ping` in `OtherMsg::Ping`).
    pub message: String,
    /// The payload expression's byte range in the WRITTEN source — E0736's
    /// span, and the reason this is recorded rather than checked in the
    /// GENERATED text a miss would otherwise be reported against.
    pub payload: (usize, usize),
}

/// **E0737** (`docs/errors/E0737.md`) — an actor declares more than one
/// `receive<T>` slot for the SAME message type. The per-actor dispatch is a
/// tag → handler table with room for exactly one handler per tag, so a
/// second slot for a type already declared would leave the table with two
/// handlers for one tag. Refused HERE, at the message type the receives
/// already compare structurally on (the fully-qualified text the roster pass
/// above settled) — never left for the SECOND parse to trip over the
/// resulting duplicate `fn ck_send_<leaf>` declaration, which used to report
/// **E0304** on a generated symbol the author never wrote, at a line past the
/// end of their file. Primary span on the duplicate's `<T>` argument;
/// secondary label on the first slot's.
///
/// The duplicate is also DROPPED from `receives` here, so nothing downstream
/// (the impl emission, `super::lifecycle::emit_runtime_fns`) generates its
/// second `ck_send_<leaf>` — one honest diagnostic replaces the E0304
/// cascade, the same shape [`super::destructuring_binder_error`]'s fresh-`m`
/// fallback keeps E0312 to one code.
pub(super) fn check_duplicate_receives(
    actor: &str,
    receives: &mut Vec<ReceiveParts<'_>>,
    diags: &mut Vec<Diagnostic>,
) {
    let mut first: std::collections::HashMap<String, Span> = std::collections::HashMap::new();
    let mut dup_at: Vec<usize> = Vec::new();
    for (i, r) in receives.iter().enumerate() {
        if let Some(&first_span) = first.get(&r.msg_text) {
            diags.push(
                Diagnostic::error(
                    "E0737",
                    format!(
                        "actor `{actor}` declares more than one `receive` for `{}` — one \
                         receive slot per message type (the dispatch is a tag → handler table)",
                        r.msg_text
                    ),
                    r.msg_span,
                )
                .with_label(first_span, "first declared here"),
            );
            dup_at.push(i);
        } else {
            first.insert(r.msg_text.clone(), r.msg_span);
        }
    }
    for i in dup_at.into_iter().rev() {
        receives.remove(i);
    }
}
