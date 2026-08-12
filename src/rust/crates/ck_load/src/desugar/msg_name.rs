//! How a message TYPE's written spelling becomes the names the §2a expansion
//! spells its generated symbols with — the one derivation both ends of a send
//! agree on. Split from `lifecycle.rs` for the R3 file-LoC cap.
//!
//! Two functions, one for each audience:
//!
//! - [`msg_leaf`] — the message's own name, as the author wrote it. It is what
//!   a diagnostic or a generated crash sentence quotes back
//!   (`` `receive<Inc>` declares `concurrency 4` ``), and it is the key the
//!   whole-closure receive-set check (**E0736**,
//!   `crate::loader::send_check`) compares a send site's message against.
//! - [`msg_ident`] — the same leaf reduced to an IDENTIFIER, which is what a
//!   generated `fn ck_send_<…>` symbol has to be.
//!
//! For every spelling that already is an identifier the two coincide, which is
//! why the receive side (`super::lifecycle`) and the send side
//! (`super::rewrite`) still meet on the same symbol.

/// The last **top-level** path segment of a message type's spelling — the
/// message's own name (`Inc`; `Other::Msg` → `Msg`).
///
/// Top-level means the `::` scan does not descend into a generic argument
/// list: `List<Todo::Task, 12>` is ONE segment, not `Task, 12>`. A plain
/// `rsplit("::")` cut inside the `<…>` and handed back a fragment of the
/// author's own spelling — which is what the generated prose would then have
/// quoted back at them.
pub(crate) fn msg_leaf(msg: &str) -> &str {
    let msg = msg.trim();
    let bytes = msg.as_bytes();
    let mut depth = 0usize;
    let mut cut = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'<' => depth += 1,
            b'>' => depth = depth.saturating_sub(1),
            b':' if depth == 0 && bytes.get(i + 1) == Some(&b':') => {
                i += 2;
                cut = i;
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    msg[cut..].trim()
}

/// The **identifier** a generated `ck_send_<…>` symbol is spelled with —
/// [`msg_leaf`] reduced to the identifier character set.
///
/// A message type's spelling is not always an identifier: a generic one
/// (`List<Item, 4>` — an ordinary bounded value type, legal on a `receive`
/// slot) is a type EXPRESSION. Splicing it verbatim wrote
/// `fn ck_send_List<Item, 4>(…)`, which the parser reads as a generic
/// PARAMETER list and rejects at the first non-identifier, taking every line
/// the expansion wrote below it down with it. The symbol is the compiler's own
/// name for the slot, so it takes the identifier; the author's spelling stays
/// on the message type annotation beside it, and in the prose [`msg_leaf`]
/// feeds.
///
/// For every spelling that already IS an identifier this is the identity, so
/// the send SITE — which derives its leaf off the payload's qualified head,
/// and can only ever name a constructor path — keeps meeting the receive side
/// on the same symbol.
pub(crate) fn msg_ident(msg: &str) -> String {
    let mut out = String::with_capacity(msg.len());
    for ch in msg_leaf(msg).chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
        } else if !out.is_empty() && !out.ends_with('_') {
            out.push('_');
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{msg_ident, msg_leaf};

    #[test]
    fn a_plain_spelling_is_its_own_leaf_and_identifier() {
        assert_eq!(msg_leaf("Inc"), "Inc");
        assert_eq!(msg_ident("Inc"), "Inc");
        assert_eq!(msg_leaf("CounterMessage::Inc"), "Inc");
        assert_eq!(msg_ident("Other::Msg"), "Msg");
    }

    #[test]
    fn the_leaf_scan_does_not_descend_into_a_generic_argument_list() {
        // A `rsplit("::")` cut INSIDE the `<…>` and returned `Task, 12>`.
        assert_eq!(msg_leaf("List<Todo::Task, 12>"), "List<Todo::Task, 12>");
        assert_eq!(
            msg_leaf("Mod::List<Todo::Task, 12>"),
            "List<Todo::Task, 12>"
        );
    }

    #[test]
    fn a_generic_spelling_reduces_to_one_identifier() {
        assert_eq!(msg_ident("List<Item, 4>"), "List_Item_4");
        assert_eq!(msg_ident("List<Todo::Task, 12>"), "List_Todo_Task_12");
        assert_eq!(msg_ident("Mod::List<Item, 4>"), "List_Item_4");
    }

    #[test]
    fn surrounding_whitespace_is_not_part_of_either_name() {
        assert_eq!(msg_leaf("  Inc  "), "Inc");
        assert_eq!(msg_ident(" List<Item, 4> "), "List_Item_4");
    }
}
