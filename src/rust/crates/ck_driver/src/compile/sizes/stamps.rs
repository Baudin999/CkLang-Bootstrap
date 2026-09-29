//! **Bound stamps, priced one by one** (`docs/05-control.md`, "A bound may be
//! an argument").
//!
//! `fn zeros(count: Size) -> List<Int, count>` has no frame of its own: its
//! `let out: List<Int, count>` is as big as the caller says. The emit path
//! stamps one copy per value (`super::super::mono`), and this query prices
//! exactly those copies: each call a body makes to a bound template is minted
//! through the SAME [`MonoTable`] the emit path uses, the copy's checked types
//! are rewritten by the SAME [`MonoTable::stamped_results`], and the call edge runs to
//! the copy instead of the template. So `fn main`'s deepest chain runs through
//! `zeros` at 8 and is a number, while the template's own row stays what it
//! is: a frame with a bound nobody supplied.
//!
//! LC6 type-generic stamps are minted by the same walk and dropped here: this
//! query still reports a generic template's own frame, as it always has.

use ck_codegen::IntrinsicTargets;
use ck_hir::{Body, ExprKind, FnId, Interner};
use ck_types::{Ty, TypeckResults};

use super::super::Tables;
use super::super::mono::{MonoTable, PendingStamp, stamps_for_body};

/// The stamp registry one size query mints into.
pub(super) struct Stamps {
    table: MonoTable,
    pending: Vec<PendingStamp>,
    intrinsics: IntrinsicTargets,
}

impl Stamps {
    /// An empty registry over the closure's bound templates.
    pub(super) fn new(tables: &Tables, intrinsics: &IntrinsicTargets) -> Self {
        Self {
            table: MonoTable::new(tables),
            pending: Vec::new(),
            intrinsics: intrinsics.clone(),
        }
    }

    /// Whether `id` is a bound template, priced per stamp.
    pub(super) fn is_template(&self, id: FnId) -> bool {
        self.table.is_bound_template(id)
    }

    /// The bound-template stamps one checked body calls, as `(template,
    /// stamp)` pairs in HIR order, minting any not seen before. `current` is
    /// the stamp this body is, for the self-recursion guard. A body the walk
    /// refuses to stamp contributes nothing, so its calls stay on the
    /// template and are priced as the template: unbounded, never guessed.
    pub(super) fn calls(
        &mut self,
        hir: &Body,
        types: &TypeckResults,
        current: Option<(FnId, &[Ty])>,
        interner: &mut Interner,
    ) -> Vec<(FnId, FnId)> {
        let Ok(stamps) = stamps_for_body(
            hir,
            types,
            &self.intrinsics,
            interner,
            &mut self.table,
            &mut self.pending,
            current,
        ) else {
            return Vec::new();
        };
        hir.iter()
            .filter_map(|e| match &e.kind {
                ExprKind::Call { callee, .. } => stamps.lookup(hir.expr(*callee).span),
                _ => None,
            })
            .filter_map(|stamped| {
                let (orig, _) = self.table.stamp_origin(stamped)?;
                self.is_template(orig).then_some((orig, stamped))
            })
            .collect()
    }

    /// The bound stamps minted since the last call, to be planned.
    pub(super) fn take_pending(&mut self) -> Vec<PendingStamp> {
        let pending = std::mem::take(&mut self.pending);
        pending
            .into_iter()
            .filter(|p| self.is_template(p.orig))
            .collect()
    }

    /// One stamp's checked results, exactly as the emit path lowers it
    /// ([`MonoTable::stamped_results`]).
    pub(super) fn stamped_types(
        &self,
        stamp: &PendingStamp,
        types: TypeckResults,
        hir: &Body,
        (tables, interner): (&Tables, &Interner),
    ) -> TypeckResults {
        self.table
            .stamped_results(tables, (stamp.orig, &stamp.args), (types, hir), interner)
    }
}

/// `callees` with each template this body calls at a stamp replaced by those
/// stamps, in the order the body calls them. A template the body also reaches
/// with no stamp (a refused walk) keeps its own edge.
pub(super) fn retarget(callees: Vec<FnId>, calls: &[(FnId, FnId)]) -> Vec<FnId> {
    let mut out = Vec::with_capacity(callees.len() + calls.len());
    for id in callees {
        let stamped: Vec<FnId> = calls
            .iter()
            .filter(|(orig, _)| *orig == id)
            .map(|(_, s)| *s)
            .collect();
        if stamped.is_empty() {
            out.push(id);
        } else {
            for s in stamped {
                if !out.contains(&s) {
                    out.push(s);
                }
            }
        }
    }
    out
}

/// The label a stamp's row carries: its template's, and the key it was
/// stamped at (`fn zeros [stamp: 8]`).
pub(super) fn label(template: &str, args: &[Ty], interner: &Interner) -> String {
    let rendered: Vec<String> = args
        .iter()
        .map(|a| ck_types::display(a, interner).to_string())
        .collect();
    format!("{template} [stamp: {}]", rendered.join(", "))
}
