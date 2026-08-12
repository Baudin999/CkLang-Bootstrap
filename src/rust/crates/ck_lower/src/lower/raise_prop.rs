//! LC10's raise-site + propagation-walk half of the desugaring — split from
//! [`super::raise_lower`] (registration / scope finalization) to stay under
//! the R3 per-file line-count cap. See `raise_lower` for the design
//! notes and `crate::raise_cell` for the cell layout law.

use std::sync::Arc;

use ck_hir::{self as hir, ExprId as HirExprId};
use ck_span::Span;
use ck_types::Ty;

use crate::floor_ir::{ConstVal, ExprId, ExprKind, ScalarBinOp, StmtKind, Terminator};
use crate::layout::{RecordLayout, ValueRepr};
use crate::raise_cell;

use super::raise_facts::{ErrValueShape, PropStep, ScopeEvent};
use super::{LowerError, Lowering};

impl Lowering<'_> {
    /// Desugar `Panic::raise(payload, hint)`: store the pending raise into
    /// the cell (payload words, type name, hint, site span, then the tag —
    /// the commit — last), walk the propagation, and leave the walk's dead
    /// continuation as the current block (the raise's "value" is a dummy the
    /// projection keeps spanned; control never reads it).
    pub(super) fn lower_raise(
        &mut self,
        hid: HirExprId,
        args: &[HirExprId],
    ) -> Result<ExprId, LowerError> {
        let span = self.hir.expr(hid).span;
        // The three-arg cause overload does not lower yet (the cause chain
        // rides the FS6 meta work) — an honest error, never a dropped cause.
        let &[payload, hint] = args else {
            return Err(LowerError::RaiseShape(span));
        };
        let pay_span = self.hir.expr(payload).span;
        let Some(Ty::Nominal { id, .. }) = self.types.types.get(&payload).cloned() else {
            return Err(LowerError::RaiseShape(pay_span));
        };
        let facts = self
            .raise_facts
            .type_facts(id)
            .cloned()
            .ok_or(LowerError::RaiseShape(pay_span))?;
        let pval = self.lower_expr(payload)?;
        match &facts.shape {
            ErrValueShape::Word => {
                // One-word payload: a bare-variant tag (P2.3 immediate).
                let repr = self.floor_repr(pval);
                if !matches!(repr, Some(ValueRepr::Int | ValueRepr::Variant)) {
                    return Err(LowerError::RaiseShape(pay_span));
                }
                self.cell_store(raise_cell::PAYLOAD, pval, span);
            }
            ErrValueShape::Record(layout) => self.raise_record_payload(pval, layout, pay_span)?,
            ErrValueShape::Inexpressible => {
                return Err(LowerError::RaiseShape(pay_span));
            }
        }
        let name = self
            .builder
            .alloc(ExprKind::Const(ConstVal::Str(facts.name.clone())), span);
        let string_ty = self.builder.string_ty();
        self.builder.record_type(name, string_ty);
        self.cell_store(raise_cell::NAME_PTR, name, span);
        let hint_val = self.lower_expr(hint)?;
        self.cell_store(raise_cell::HINT_PTR, hint_val, span);
        let file = self.int_const(i64::from(span.file.0), span);
        self.cell_store(raise_cell::SPAN_FILE, file, span);
        let start = self.int_const(i64::from(span.start.0), span);
        self.cell_store(raise_cell::SPAN_START, start, span);
        let end = self.int_const(i64::from(span.end.0), span);
        self.cell_store(raise_cell::SPAN_END, end, span);
        let tag = self.int_const(facts.tag, span);
        self.cell_store(raise_cell::TAG, tag, span);
        self.emit_propagation(span)?;
        // The dead continuation: the enclosing walk keeps appending here; the
        // scope end terminates it (unreachable, well-formed).
        self.current = self.builder.create_block(span);
        let dummy = self.int_const(0, span);
        self.record_type(dummy, hid);
        Ok(dummy)
    }

    /// Copy a record payload's fields into the cell's payload area, in the
    /// facts layout's (declaration) order — the same plan the trap side
    /// copies out under, so the offsets agree across functions.
    fn raise_record_payload(
        &mut self,
        pval: ExprId,
        layout: &Arc<RecordLayout>,
        span: Span,
    ) -> Result<(), LowerError> {
        if layout.size > raise_cell::PAYLOAD_WORDS * 8 {
            return Err(LowerError::RaiseShape(span));
        }
        let ExprKind::Ref(hir::Resolution::Local(base)) = self.builder.expr(pval).kind else {
            return Err(LowerError::RaiseShape(span));
        };
        let src_layout = self
            .record_locals
            .get(&base)
            .cloned()
            .ok_or(LowerError::RaiseShape(span))?;
        for slot in &layout.fields {
            let src = src_layout
                .field(slot.name)
                .cloned()
                .ok_or(LowerError::RaiseShape(span))?;
            if src.repr.word_count() != slot.repr.word_count() {
                return Err(LowerError::RaiseShape(span));
            }
            let addr = self.local_ref(base, span);
            let load = self.builder.alloc(
                ExprKind::Load {
                    addr,
                    offset: src.offset,
                    repr: src.repr,
                },
                span,
            );
            self.cell_store(raise_cell::PAYLOAD + slot.offset, load, span);
        }
        Ok(())
    }

    /// Emit the post-call cell check: pending-raise → the propagation walk,
    /// clear → fall through.
    pub(super) fn emit_post_call_check(&mut self, span: Span) -> Result<(), LowerError> {
        let tag = self.cell_load(raise_cell::TAG, span);
        let zero = self.int_const(0, span);
        let cond = self.builder.alloc(
            ExprKind::ScalarOp {
                op: ScalarBinOp::Ne,
                ty: ck_hir::LeafRepr::word_int(),
                a: tag,
                b: zero,
            },
            span,
        );
        let bool_ty = self.builder.bool_ty();
        self.builder.record_type(cond, bool_ty);
        let walk = self.builder.create_block(span);
        let fall_through = self.builder.create_block(span);
        let cur = self.current;
        self.builder.terminate(
            cur,
            Terminator::Branch {
                cond,
                then_block: walk,
                else_block: fall_through,
            },
        );
        self.current = walk;
        self.emit_propagation(span)?;
        self.current = fall_through;
        Ok(())
    }

    /// Walk the enclosing scopes' events newest-first with a pending raise in
    /// the cell: run each `defer`, test each `trap` (jump into its handler on
    /// a tag match; a wildcard matches unconditionally), and fall off the
    /// frame with the dummy return when nothing intercepts — the caller's
    /// check propagates from there.
    pub(super) fn emit_propagation(&mut self, span: Span) -> Result<(), LowerError> {
        let steps: Vec<PropStep> = self
            .scopes
            .iter()
            .rev()
            .flat_map(|scope| scope.events.iter().rev())
            .map(|ev| match ev {
                ScopeEvent::Defer(e, s) => PropStep::Defer(*e, *s),
                ScopeEvent::Trap(site) => PropStep::Trap {
                    entry: site.entry,
                    tags: site.tags.clone(),
                },
            })
            .collect();
        for step in steps {
            match step {
                PropStep::Defer(e, dspan) => self.emit_defer_expr(e, dspan)?,
                PropStep::Trap { entry, tags: None } => {
                    let cur = self.current;
                    self.builder.terminate(
                        cur,
                        Terminator::Jump {
                            block: entry,
                            args: vec![],
                        },
                    );
                    return Ok(());
                }
                PropStep::Trap {
                    entry,
                    tags: Some(tags),
                } => {
                    for tag in tags {
                        let t = self.cell_load(raise_cell::TAG, span);
                        let k = self.int_const(tag, span);
                        let cond = self.builder.alloc(
                            ExprKind::ScalarOp {
                                op: ScalarBinOp::Eq,
                                ty: ck_hir::LeafRepr::word_int(),
                                a: t,
                                b: k,
                            },
                            span,
                        );
                        let bool_ty = self.builder.bool_ty();
                        self.builder.record_type(cond, bool_ty);
                        let next = self.builder.create_block(span);
                        let cur = self.current;
                        self.builder.terminate(
                            cur,
                            Terminator::Branch {
                                cond,
                                then_block: entry,
                                else_block: next,
                            },
                        );
                        self.current = next;
                    }
                }
            }
        }
        let term = self.dummy_return(span);
        let cur = self.current;
        self.builder.terminate(cur, term);
        Ok(())
    }

    /// Emit one registered defer's expression for effect. A defer whose root
    /// is a may-raise call is sanctioned without a post-check: a raise
    /// escaping a defer mid-teardown overwrites the cell ("last raise wins")
    /// and the already-running propagation carries it outward.
    ///
    /// The body is lowered in **statement position** — `defer { … }` is run
    /// for its effects and its value, if any, is discarded — so a tail-less
    /// block body (`defer { store(…); }`, the common shape) is the valueless
    /// form [`Self::lower_optional_value`] already reports as `None`, not an
    /// honest [`ExprKind::Unsupported`](crate::floor_ir::ExprKind::Unsupported).
    pub(super) fn emit_defer_expr(&mut self, e: HirExprId, span: Span) -> Result<(), LowerError> {
        if self.is_may_raise_call(e) {
            self.checked_call_ok = Some(e);
        }
        if let Some(id) = self.lower_optional_value(e)? {
            self.push_stmt(StmtKind::Expr(id), span);
        }
        Ok(())
    }

    /// The dummy return a propagating frame falls off with: shaped by the
    /// body's checked type so every entry wrapper's `ReturnMode` accepts it
    /// (the value is never read — the caller checks the cell first).
    pub(super) fn dummy_return(&mut self, span: Span) -> Terminator {
        let body_ty = self.body_ty.clone();
        // A **flat-descriptor**-returning body (a `String`, a `List`, any POD
        // `newtype`) needs a dummy of the declaration's own word count — one
        // `Int` 0 would leave the remaining return slots unfilled. Shape-keyed
        // on the declared representation, never a well-known id.
        let flat_dummy = body_ty
            .clone()
            .and_then(|ty| crate::layout::value_repr_of_ty(&self.builder, &ty))
            .and_then(|repr| match repr {
                crate::layout::ValueRepr::Flat(layout) => Some(layout),
                _ => None,
            });
        // A RECORD-returning body (the §2a `Actor::start` → `ActorRef`, whose
        // register call is may-raise): the dummy is a fresh frame of the
        // record's own layout, so the flattened-words return path emits
        // word-shaped slots that are never read — an `Int` 0 would break the
        // return ABI (and over-write a narrower frame).
        let record_dummy = body_ty
            .clone()
            .filter(|_| flat_dummy.is_none())
            .and_then(|ty| self.record_layout_of_ty(&ty).map(|l| (ty, l.size)));
        match body_ty {
            Some(Ty::Unit) | None => Terminator::Return(None),
            Some(ty) => {
                if let Some(layout) = flat_dummy {
                    let mut words = Vec::with_capacity(layout.fields.len());
                    for _ in 0..layout.fields.len() {
                        words.push(self.int_const(0, span));
                    }
                    let value = self
                        .builder
                        .alloc(ExprKind::FlatValue { layout, words }, span);
                    self.builder.record_type(value, ty);
                    return Terminator::Return(Some(value));
                }
                if let Some((ty, size)) = record_dummy {
                    let frame = self.builder.alloc(ExprKind::FrameAlloc { size }, span);
                    self.builder.record_type(frame, ty);
                    return Terminator::Return(Some(frame));
                }
                let zero = self.int_const(0, span);
                Terminator::Return(Some(zero))
            }
        }
    }

    /// A fresh `Const(Int(v))` node.
    pub(super) fn int_const(&mut self, v: i64, span: Span) -> ExprId {
        let id = self
            .builder
            .alloc(ExprKind::Const(ConstVal::int_word(v)), span);
        let int_ty = self.builder.int_ty();
        self.builder.record_type(id, int_ty);
        id
    }

    /// A fresh reference to the raise cell's base address.
    pub(super) fn raise_slot(&mut self, span: Span) -> ExprId {
        self.builder
            .cell_base(raise_cell::SYMBOL, raise_cell::SIZE, span)
    }

    /// Push `Store(raise cell, offset, value)` as an effect statement (a
    /// `String`-shaped value stores its two words consecutively, the LC3
    /// `Store` law).
    pub(super) fn cell_store(&mut self, offset: u32, value: ExprId, span: Span) {
        let addr = self.raise_slot(span);
        let store = self.builder.alloc(
            ExprKind::Store {
                addr,
                offset,
                value,
            },
            span,
        );
        self.push_stmt(StmtKind::Expr(store), span);
    }

    /// `Load(raise cell, offset)` of one `Int` word.
    pub(super) fn cell_load(&mut self, offset: u32, span: Span) -> ExprId {
        let id = self.cell_load_repr(offset, ValueRepr::Int, span);
        let int_ty = self.builder.int_ty();
        self.builder.record_type(id, int_ty);
        id
    }

    /// `Load(raise cell, offset, repr)` — a payload slot's word(s).
    pub(super) fn cell_load_repr(&mut self, offset: u32, repr: ValueRepr, span: Span) -> ExprId {
        let addr = self.raise_slot(span);
        self.builder
            .alloc(ExprKind::Load { addr, offset, repr }, span)
    }
}
