//! The mailbox the §2a expansion reserves for one `receive` slot — the
//! `concurrency N` tail clause (owner decision D2, 2026-08-11) and the row the
//! sizing path reads back.
//!
//! There is exactly ONE source for a mailbox's slot count: the clause the
//! author wrote. It is read here, written into the generated `ck_mbb_i()` text
//! by `lifecycle.rs`, and carried to `ck_types::Mailbox` through
//! [`MailboxSpec`] — never re-derived, never mirrored as a constant on the
//! driver side.

use ck_diag::Diagnostic;
use ck_lex::SyntaxKind;
use ck_syntax::SyntaxNode;

use super::{child_node_of, child_token_span, cst};

/// One `receive` slot's mailbox, as the §2a expansion reserved it (D1/D2).
#[derive(Debug, Clone)]
pub struct MailboxSpec {
    /// The message type text the slot dispatches on, fully qualified as the
    /// expansion writes it (`CounterMessage::Inc`) — the label a per-mailbox
    /// size report names the term by.
    pub message: String,
    /// The slot's declared `concurrency N` (the desugar's default when the
    /// slot wrote no clause) — the block count, written into the generated
    /// text and read back by the sizing path.
    pub concurrency: u64,
    /// The byte range of the width-seat placeholder whose driver-resolved ABI
    /// width IS this mailbox's message width. The sizing path looks the width
    /// up by this span rather than re-deriving it (`seat_resolve`).
    pub width_seat: (usize, usize),
    /// This receive handler's derived purity tier (owner decision D6 —
    /// `super::tier`). Not a size fact: it rides the per-`receive` row because
    /// the row is where per-`receive` facts already reach the report, and
    /// `ckc sizes` prints it on this mailbox's line. Nothing declares it and no
    /// generated signature depends on it.
    pub tier: super::ReceiveTier,
}

/// The mailbox depth a `receive` slot gets when it writes no `concurrency`
/// clause (owner decision D2, 2026-08-11). Four slots — the number every
/// pre-clause receive in the corpus is now sized at, so the default is a
/// statement about what a handler needs, not a compatibility shim.
pub(crate) const DEFAULT_CONCURRENCY: u64 = 4;

/// The largest `concurrency N` a slot may declare. It is the scan bound in
/// `Slots.ck` (`while<1024>` over the slot array): a mailbox deeper than the
/// scan could not be searched, so the bound and the cap are ONE number, refused
/// at the surface rather than tripped as `IterationBound::Exceeded` at runtime.
pub(crate) const MAX_CONCURRENCY: u64 = 1024;

/// The slot's declared mailbox depth, or [`DEFAULT_CONCURRENCY`] when it wrote
/// no `concurrency` clause (D2). The clause's value is a bare integer literal
/// (the parser's E0113 covers anything else); this reads it and enforces the one
/// semantic rule the grammar cannot — the depth is a REAL bound, so `0` reserves
/// a mailbox nothing can ever be delivered into, and a depth past
/// [`MAX_CONCURRENCY`] is deeper than the slot scan that has to search it.
pub(super) fn read_concurrency(src: &str, node: &SyntaxNode, diags: &mut Vec<Diagnostic>) -> u64 {
    let Some(clause) = child_node_of(node, SyntaxKind::ConcurrencyClause) else {
        return DEFAULT_CONCURRENCY;
    };
    // The parser already emits E0113 for a non-literal count — but an actor
    // page is RE-parsed after expansion and only the second parse's diagnostics
    // survive, so a refusal that must reach the author has to be raised here,
    // where the desugar's own diagnostics are kept.
    let Some(lit) = child_token_span(clause, SyntaxKind::IntLit) else {
        diags.push(Diagnostic::error(
            "E0315",
            "`concurrency` takes a bare integer slot count (`concurrency 12`) — the mailbox \
             depth is a compile-time bound, so it is a written number, never an expression, a \
             constant or an annotated literal"
                .to_owned(),
            clause.span,
        ));
        return DEFAULT_CONCURRENCY;
    };
    let declared: Option<u64> = cst::text(src, lit).replace('_', "").parse().ok();
    match declared {
        Some(n) if (1..=MAX_CONCURRENCY).contains(&n) => n,
        _ => {
            diags.push(Diagnostic::error(
                "E0315",
                format!(
                    "`concurrency` declares how many slots this receive's mailbox reserves, so \
                     it must be between 1 and {MAX_CONCURRENCY} — a depth of 0 reserves a \
                     mailbox no message can ever be delivered into, and a depth past \
                     {MAX_CONCURRENCY} is deeper than the bounded scan that searches it \
                     (`Slots.ck`'s `while<{MAX_CONCURRENCY}>`)"
                ),
                clause.span,
            ));
            DEFAULT_CONCURRENCY
        }
    }
}
