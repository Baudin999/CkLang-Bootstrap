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

use ck_hir::{ExprId as HirExprId, LocalId};
use ck_span::Span;
use ck_types::Ty;

use crate::floor_ir::{ConstVal, ExprId, ExprKind, LetBinding, StmtKind};
use crate::layout::{Crossing, RecordLayout};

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
            // The region law (§0/§2a): a record-typed local — the receiver
            // param foremost — is an in-place `with mut` target; records pass
            // by reference, so the store lands in the memory the caller passed
            // (the actor region for a §2a receiver). A `let`-bound record is
            // re-registered by its binder path unchanged; marking it here
            // additionally makes its fields in-place-mutable, the same one
            // record + `with mut` law.
            self.mut_records.insert(local);
        }
    }

    /// The base local a record construction lays its fields over. Ordinarily a
    /// fresh frame (`bind_frame_base`); for a SEATED literal — the
    /// §2a-generated `Actor::start`'s default-init (`lower::seats`,
    /// `plan_actor_state.md` §5/§6) — it is the acquired REGION base, so the
    /// initializers run ONCE into the actor's region and the receiver the
    /// caller passes on IS that region.
    pub(super) fn ctor_base(&mut self, hid: HirExprId, span: Span, size: u32) -> LocalId {
        match self.seats.seated(span) {
            Some(region) => {
                let addr = self.local_ref(region, span);
                self.record_type(addr, hid);
                let seated = self.fresh_local();
                self.push_stmt(
                    StmtKind::Let {
                        binding: LetBinding::Simple(Some(seated)),
                        value: addr,
                    },
                    span,
                );
                self.local_words.insert(seated, 1);
                seated
            }
            None => self.bind_frame_base(hid, size, span),
        }
    }

    /// The shared ABI layout of a **frame**-shaped type, or `None` — a nominal
    /// whose `TypeId` has a [`crate::layout::RecordLayouts`] row that is not a
    /// [`Crossing::Flat`] descriptor. Selection is by `TypeId`, never by name;
    /// type ARGUMENTS are ignored — a row exists only for a record whose fields
    /// are all concrete (the phantom-parameter law,
    /// `record_abi::build_record_layouts`), so the head id alone selects the one
    /// shape.
    ///
    /// A `newtype`'s flat row is excluded because a frame layout answers a
    /// different question than a word list: it says "this value is ONE base
    /// pointer into these bytes". A `String<8>` / `List<T, n>` local is not
    /// that — it is the words themselves — so seeding it as a frame base would
    /// bind it to one word and lose its `len` half.
    pub(super) fn record_layout_of_ty(&self, ty: &Ty) -> Option<Arc<RecordLayout>> {
        match ty {
            Ty::Nominal { id, .. } => self
                .record_layouts
                .get(id)
                .filter(|l| l.crossing != Crossing::Flat)
                .map(Arc::clone),
            _ => None,
        }
    }

    /// The generic record-typed VALUE expression — a record-returning CALL
    /// (`let mut p = createPerson()`), a record-typed field projection as a
    /// `with` base (`p.Address with { … }`), or any other expression whose
    /// CHECKED type carries a shared ABI row (`record_abi`): its lowered
    /// value IS a frame base word (the by-ref record law / the return-area
    /// repack), so bind it to a fresh local and register the row.
    /// Shape-selected on the type's layout row, never a name; a row-less
    /// type keeps the honest error.
    pub(super) fn lower_record_value_expr(
        &mut self,
        hid: HirExprId,
    ) -> Result<(LocalId, Arc<RecordLayout>), crate::lower::LowerError> {
        let span = self.hir.expr(hid).span;
        let layout = self
            .types
            .types
            .get(&hid)
            .and_then(|ty| self.record_layout_of_ty(ty));
        let Some(layout) = layout else {
            return Err(crate::lower::LowerError::RecordLayout(span));
        };
        let value = self.lower_expr(hid)?;
        let base = self.fresh_local();
        self.push_stmt(
            StmtKind::Let {
                binding: LetBinding::Simple(Some(base)),
                value,
            },
            span,
        );
        self.local_words.insert(base, 1);
        self.record_locals.insert(base, Arc::clone(&layout));
        Ok((base, layout))
    }

    /// A driver-settled CONST SEAT (`lower::seats`): the marked `0::usize`
    /// placeholder lowers to a number the driver settled and surface text
    /// cannot spell — a message record's ABI byte width for the §2a routing
    /// text's block sizing (`sizeof` is the arena fold and refuses
    /// String-bearing records), or a provider instance's roster position
    /// (owner ruling #38 — a fact of `Program.ck`, not of the page the
    /// placeholder is written on). `None` for every unmarked expression — the
    /// ordinary-body identity path.
    /// (The PLACEMENT seat below is the same channel and the same question —
    /// "did the driver settle this placeholder?" — so one lookup serves both
    /// and the walk has one seat hook, not two.)
    pub(super) fn settled_seat(&mut self, hid: HirExprId, span: Span) -> Option<ExprId> {
        let Some(value) = self.seats.const_at(span) else {
            return self.plex_seat(hid, span);
        };
        let id = self
            .builder
            .alloc(ExprKind::Const(ConstVal::int_word(i64::from(value))), span);
        self.record_type(id, hid);
        Some(id)
    }

    /// A driver-settled PLACEMENT SEAT (`lower::seats`, owner ruling #43): the
    /// marked `0::usize` placeholder lowers to one declared roster instance's
    /// FIELD ADDRESS inside the program plex — the plex's base plus the
    /// record-offset law's Σ, which is what "a declared instance's location is
    /// a compile-time fact" means as Floor IR.
    ///
    /// Nothing per-instance is emitted: one [`ExprKind::CellBase`] names the
    /// plex (`(symbol, size)` as data, the generic cell mechanism), and one
    /// [`ExprKind::Offset`] adds the field's own byte offset. `None` for every
    /// unmarked expression — the ordinary-body identity path.
    pub(super) fn plex_seat(&mut self, hid: HirExprId, span: Span) -> Option<ExprId> {
        let field = self.seats.plex_at(span)?;
        let base = self
            .builder
            .cell_base(crate::program_plex::SYMBOL, field.plex_bytes, span);
        let index = self.builder.alloc(
            ExprKind::Const(ConstVal::int_word(i64::from(field.offset))),
            span,
        );
        let id = self.builder.alloc(
            ExprKind::Offset {
                base,
                index,
                stride: 1,
            },
            span,
        );
        self.record_type(id, hid);
        Some(id)
    }
}
