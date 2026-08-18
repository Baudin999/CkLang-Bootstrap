//! The written `effect` row, bound to the function that wrote it.
//!
//! [`super::effects::check_effect_rows`] asks whether a row entry DENOTES, and
//! deliberately has no notion of where the row was written — one generic walk
//! for [`ck_syntax::SyntaxKind::EffectClause`], so all four row positions are
//! covered by construction. That is the right shape for E0506 and the wrong
//! shape for the row LAW: "the row names exactly the effects a body incurs
//! directly" is a claim about a BODY, so checking it needs the row and the body
//! joined, which means knowing whose row it is.
//!
//! This module is that join, and it is a join rather than a second walk: the
//! enumeration comes from [`crate::fns::module_fns`], already the canonical
//! answer to "every function this module declares". Three properties fall out
//! of reusing it instead of re-deriving the set here:
//!
//! - **Actor slots are covered without naming them.** The §2a desugar rebuilds
//!   each slot as an `impl` method, carrying the head text — row included —
//!   verbatim into the generated source, so a slot arrives here as an ordinary
//!   impl method. Nothing in this file knows what an actor is.
//! - **Bodiless declarations are excluded without an exemption.** A `trait`
//!   method and an `effect` operation are SPECIFICATIONS: they declare a
//!   signature and no body, so they incur nothing and there is no claim to
//!   check. `module_fns` already skips both (its `DeclHead` match is
//!   exhaustive, which is what makes the omission a decision rather than a
//!   gap), so the row law inherits the right domain instead of allow-listing
//!   its way to it.
//! - **A declaration whose identity never landed is absent.** A nameless
//!   parser-recovered `fn`, an E0304 collision, an impl method N1 never minted
//!   — each was diagnosed upstream and has no `FnId` to key a row against.
//!
//! # Every function is recorded, including the ones that wrote no row
//!
//! A fn with no row maps to an EMPTY entry list, never to an absent key. The
//! two are different claims: "I incur nothing" is what an omitted row says, and
//! it is exactly the claim E0413 refutes. Dropping row-less fns would make the
//! under-declared case — the common one — unrepresentable.
//!
//! # Entries that do not denote are dropped, not carried
//!
//! An entry naming no declared effect is already E0506, so it is omitted here
//! rather than passed along as an unresolved name. One defect, one diagnostic:
//! a misspelled row entry must not also read as an over-declaration.

use ck_effects::rows::{RowEntry, WrittenRow, WrittenRows};
use ck_hir::{Interner, ModuleScope};
use ck_syntax::SyntaxNode;

use crate::effects::ProjectEffectTable;
use crate::fns::module_fns;

/// Collect the written row of every function `tree` declares, keyed by [`FnId`].
///
/// `effects` is the project-global table the entries resolve against, so a row
/// may lawfully name an effect declared in another module — the same table
/// E0506 was checked over, which is what keeps the two passes agreeing about
/// what an entry means.
#[must_use]
pub fn collect_declared_rows(
    tree: &SyntaxNode,
    src: &str,
    scope: &ModuleScope,
    effects: &ProjectEffectTable,
    interner: &mut Interner,
) -> WrittenRows {
    let mut out = WrittenRows::new();
    for f in module_fns(tree, src, scope, interner) {
        let written = f.decl.effect_row();
        // Anchored on THIS declaration's own name token, never on
        // `fn_data(f.id).span`. The two differ for a header/impl pair: N1 mints
        // the `FnId` from the `.ckh` signature, so the interner's span points at
        // the header while the body — and the row that must change — is in the
        // `.ck`. Pointing an under-declaration at a file the fix does not go in
        // is a diagnostic that sends the reader to the wrong page.
        let anchor = f
            .decl
            .name()
            .map_or_else(|| interner.fn_data(f.id).span, |n| n.span);
        let mut entries = Vec::with_capacity(written.len());
        for tok in written {
            let Some(text) = src.get(tok.span.start.0 as usize..tok.span.end.0 as usize) else {
                continue;
            };
            let sym = interner.intern(text);
            // Absent from the table ⇒ already E0506. See the module docs.
            if let Some(effect) = effects.effect(sym) {
                entries.push(RowEntry {
                    effect,
                    span: tok.span,
                });
            }
        }
        out.insert(f.id, WrittenRow { entries, anchor });
    }
    out
}
