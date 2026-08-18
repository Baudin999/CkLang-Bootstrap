//! **The row law** — a written `effect` row checked against what the body
//! actually incurs, in both directions.
//!
//! ```text
//! direct ∖ declared  →  E0413   under-declared: an effect incurred and not named
//! declared ∖ direct  →  E0509   over-declared: an effect named and not incurred
//! ```
//!
//! # Why the law lives here and not with the collection
//!
//! The comparison is over ids: an [`FnId`], a set of [`EffectId`], and the spans
//! they were written at. It needs no CST, no scope, no module. Keeping it in
//! this crate is what lets the graph and the law that reads it be one thing,
//! and it is the consumer ruling #30 reserved this crate's `ck_diag` edge for —
//! declared since the crate landed and, until now, used by nothing.
//!
//! The INPUT is abstract for the same reason [`FrameFacts`](crate::FrameFacts)
//! is: a caller supplies `(FnId, WrittenRow)` pairs from wherever it reads
//! declarations. `ck_resolve` builds them from the CST; nothing here knows that.
//!
//! # `direct`, never `total`
//!
//! Both directions compare against [`EffectGraph::direct_effects`]. That is the
//! whole content of the law — "the row names exactly the effects a body incurs
//! DIRECTLY, and transitive effects are inferred, never restated" — and it is
//! why a frame that reaches an effect only through a callee must write NO row
//! for it. Comparing against the transitive set would inverse the law: it would
//! demand exactly the restatement the law forbids.
//!
//! The transitive half is not unused, though — it is what makes the
//! over-declaration diagnostic ACTIONABLE rather than merely correct. A row
//! entry the body does not incur is usually not a typo but a restatement, and
//! [`EffectGraph::reaches`] is how the message can say which callee already
//! carries it. Every over-declaration in this repo's corpus is that shape.
//!
//! # One defect, one diagnostic
//!
//! A fn is never reported in both directions for the same effect — the two sets
//! are disjoint by construction. An entry that denotes nothing was already
//! E0506 and never reaches here (`ck_resolve::effect_rows`), so a misspelling
//! does not also read as an over-declaration.

use std::collections::BTreeMap;

use ck_diag::Diagnostic;
use ck_hir::{EffectId, FnId, Interner};
use ck_span::Span;

use crate::EffectGraph;

/// One entry of a written row: the effect it denotes, and the span of the entry
/// itself — the anchor an over-declaration points at, because the entry IS the
/// thing that is wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RowEntry {
    pub effect: EffectId,
    pub span: Span,
}

/// One function's written row.
#[derive(Debug, Clone)]
pub struct WrittenRow {
    /// The entries, in source order. **Empty means the fn wrote no row** — a
    /// claim to incur nothing, and the one E0413 most often refutes. It never
    /// means "no information".
    pub entries: Vec<RowEntry>,
    /// The declaration's name span. An under-declaration is reported here
    /// because its defect is a MISSING entry, and an absence has no span.
    pub anchor: Span,
}

impl WrittenRow {
    /// Whether this row names `effect`.
    #[must_use]
    pub fn names(&self, effect: EffectId) -> bool {
        self.entries.iter().any(|e| e.effect == effect)
    }
}

/// Written rows keyed by the function that wrote them.
///
/// `BTreeMap` so the diagnostics come out in `FnId` order — declaration order,
/// which is source order — rather than a hash order that varies between runs.
pub type WrittenRows = BTreeMap<FnId, WrittenRow>;

/// Check every supplied row against `graph`, in both directions.
///
/// A fn present in `rows` but absent from `graph` incurs nothing, so every
/// entry it wrote is an over-declaration — the honest reading, and the one a
/// body that resolved to nothing deserves.
#[must_use]
pub fn check_rows(graph: &EffectGraph, rows: &WrittenRows, interner: &Interner) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    for (&f, row) in rows {
        let direct = graph.direct_effects(f);
        // UNDER: incurred, not named. Ordered by `EffectId` (the `BTreeSet`),
        // so a body incurring two undeclared effects reports them stably.
        for &e in direct {
            if !row.names(e) {
                out.push(under_declared(f, e, row.anchor, interner));
            }
        }
        // OVER: named, not incurred. Walked in source order — the entries are
        // as written — so the diagnostics read down the row.
        for entry in &row.entries {
            if !direct.contains(&entry.effect) {
                out.push(over_declared(graph, f, entry, interner));
            }
        }
    }
    out
}

/// `E0413` — the body incurs `effect` and the row does not name it.
fn under_declared(f: FnId, effect: EffectId, anchor: Span, interner: &Interner) -> Diagnostic {
    let eff = effect_name(effect, interner);
    let func = fn_name(f, interner);
    Diagnostic::error(
        "E0413",
        format!(
            "`{func}` incurs effect `{eff}` but does not name it in an `effect` row. A row names \
             exactly the effects a body incurs directly, so an operation of `{eff}` called here \
             must be declared — write `effect {eff}` on `{func}`"
        ),
        anchor,
    )
}

/// `E0509` — the row names `effect` and the body does not incur it.
///
/// The message splits on the transitive answer, because the two cases have
/// different fixes and telling an author "you did not use this" when a callee
/// plainly does is how a correct diagnostic still wastes an afternoon.
fn over_declared(
    graph: &EffectGraph,
    f: FnId,
    entry: &RowEntry,
    interner: &Interner,
) -> Diagnostic {
    let eff = effect_name(entry.effect, interner);
    let func = fn_name(f, interner);
    let message = if let Some(callee) = carrier(graph, f, entry.effect, interner) {
        format!(
            "`{func}` names effect `{eff}` in its row but incurs no `{eff}` operation itself — \
             `{callee}`, which it calls, is what incurs it. A row names only DIRECT effects; \
             transitive ones are inferred and never restated. Delete `{eff}` from `{func}`'s row"
        )
    } else {
        // Deliberately silent about the callees. A carrier is only findable
        // among the frames the caller fed in, and a feeder may hold less than
        // the whole program — so "nothing it calls incurs one" is a claim this
        // function cannot always support, and a diagnostic never states more
        // than it knows.
        format!(
            "`{func}` names effect `{eff}` in its row but incurs no `{eff}` operation. A row \
             names exactly the effects a body incurs directly, and an effect reached only \
             through a callee is inferred rather than restated — delete `{eff}` from `{func}`'s \
             row"
        )
    };
    Diagnostic::error("E0509", message, entry.span)
}

/// The name of a direct callee that reaches `effect`, for the over-declaration
/// message. The FIRST in `FnId` order — declaration order — so the message is
/// stable; naming every carrier would bury the fix in a list.
fn carrier(graph: &EffectGraph, f: FnId, effect: EffectId, interner: &Interner) -> Option<String> {
    graph
        .callees(f)
        .iter()
        .find(|&&c| graph.reaches(c, effect))
        .map(|&c| fn_name(c, interner))
}

fn effect_name(effect: EffectId, interner: &Interner) -> String {
    interner
        .resolve(interner.effect_data(effect).name)
        .to_owned()
}

fn fn_name(f: FnId, interner: &Interner) -> String {
    interner.resolve(interner.fn_data(f).name).to_owned()
}
