//! FC-a — pre-registering record-typed locals as frame base pointers, split
//! from [`super::record_lower`] to keep it under the R3 per-file line cap.
//!
//! A record **parameter** (and a record-returning call's `let` binder) never
//! runs a body-side `let`-desugaring that would register it in `record_locals`,
//! yet its `p.f` projections must still lower to offset `Load`s off `p`'s frame
//! — exactly as a `let`-bound record's do, so the callee reads a param's fields
//! with no special path. Seeding every record-typed local from the checker's
//! `types.locals` closes that gap once, before the walk. The base word itself
//! is bound by codegen (a param's block value / the call's repacked result); a
//! `let`-bound record local is re-registered by `lower_let_binder` with its own
//! constructed layout, byte-identical for the flat records that cross.

use std::sync::Arc;

use ck_hir::LocalId;
use ck_types::Ty;

use crate::layout::RecordLayout;

use super::Lowering;

impl Lowering<'_> {
    /// Install the record ABI snapshot on the builder (so the finished `Body`
    /// carries it for codegen) and pre-register every record-typed local (from
    /// `types.locals`) as a frame base pointer with its shared layout.
    pub(super) fn seed_records(&mut self) {
        self.builder.set_record_layouts(self.record_layouts.clone());
        let seeds: Vec<(LocalId, Arc<RecordLayout>)> = self
            .types
            .locals
            .iter()
            .filter_map(|(&local, ty)| self.record_layout_of_ty(ty).map(|layout| (local, layout)))
            .collect();
        for (local, layout) in seeds {
            self.record_locals.insert(local, layout);
            self.local_words.insert(local, 1);
        }
    }

    /// The shared ABI layout of a record type, or `None` for a non-record — a
    /// nominal whose `TypeId` has a [`crate::layout::RecordLayouts`] row.
    /// Selection is by `TypeId`, never by name.
    pub(super) fn record_layout_of_ty(&self, ty: &Ty) -> Option<Arc<RecordLayout>> {
        match ty {
            Ty::Nominal { id, args } if args.is_empty() => {
                self.record_layouts.get(id).map(Arc::clone)
            }
            _ => None,
        }
    }
}
