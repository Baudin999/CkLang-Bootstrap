//! What a call carries where it stands (V5, rulings R21/R22): the integer
//! guard in front of a floor leaf that can refuse, the fit guard in front of a
//! conversion, and the raise check behind a call that may raise.
//!
//! **The integer guard.** An integer leaf is one machine instruction, and the
//! machine wraps: `iadd` of `i64::MAX` and 1 answers `i64::MIN`. So the pass
//! tests the operands first, once per refusal the operation can meet
//! (`IntOp::refusals`, the run-time half of `ck_hir::fold_int`: one machine
//! flag or compare each), and a refusal calls the live stdlib's
//! `Bounds::overflowed` / `shifted_past_width` / `divided_by_zero` — a REAL
//! CkLang raise of `IntegerBound`, the `IndexBound` guard's shape — then the
//! post-call check hands it to the enclosing `trap`s and `defer`s. The leaf
//! runs only on the lawful path:
//!
//! ```text
//!   a, b bound once
//!   Refuses(Div, DivideByZero) at i64 (a, b) ─ true ─► Bounds::divided_by_zero(); check; Trap
//!   Refuses(Div, Overflow)     at i64 (a, b) ─ true ─► Bounds::overflowed(); check; Trap
//!        │ false
//!        ▼
//!   Floor::sdiv(a, b)
//! ```
//!
//! **The fit guard.** A conversion (`x::u8`, `let b: u8 = x`,
//! `Floor::ireduce`) carries a value into another integer type and refuses one
//! that type does not hold: the value is compared with the target's bounds
//! that lie inside the source's range, and a miss raises
//! `IntegerBound::Overflow`.
//!
//! **The operand order.** Operands run in source order. A call among a
//! call's or an operator's operands is bound before the next operand is
//! lowered ([`Lowering::sequence_operand`]), so a later operand's checks and
//! guards, which are statements, cannot run ahead of it: in `f() + g()`, `f`
//! runs first, and a raise from `f` means `g` never runs.
//!
//! **The raise check.** A call to a fn that may raise is followed by the cell
//! check wherever it stands, an operand as much as a statement: its value is
//! bound, the check runs, and the expression reads the binding. Inside a
//! `defer` the check's pending branch leaves the defer body at its exit
//! (`raise_prop::emit_defer_expr`), so nothing after a raise runs and no zero
//! slot is read as a value.

use ck_hir::{self as hir, Arity, ExprId as HirExprId, FnId, IntRefusal, LeafRepr};
use ck_span::Span;
use ck_types::Ty;

use crate::floor_ir::{ConstVal, ExprId, ExprKind, ScalarBinOp, StmtKind, Terminator};

use super::raise_facts::IntLeaf;
use super::{LowerError, Lowering};

impl Lowering<'_> {
    /// The operands a call to the floor leaf `leaf` runs over, after its
    /// guard: `args` unchanged for a leaf that cannot refuse, else each bound
    /// once, every refusal tested, and references to the bound words for the
    /// lawful call. `hid` is the call (or operator) whose type the leaf runs
    /// at.
    pub(super) fn guard_int_leaf(
        &mut self,
        leaf: FnId,
        hid: HirExprId,
        args: Vec<ExprId>,
    ) -> Result<Vec<ExprId>, LowerError> {
        let span = self.hir.expr(hid).span;
        let Some(what) = self.raise_facts.int_leaf(leaf) else {
            return Ok(args);
        };
        let ty = self
            .types
            .types
            .get(&hid)
            .and_then(|ty| self.leaf_repr_of_ty(ty))
            .filter(|repr| !repr.float)
            .ok_or(LowerError::IntegerUnguarded(span))?;
        let (op, arity) = match what {
            IntLeaf::Convert => {
                let [arg] = args.as_slice() else {
                    return Err(LowerError::IntegerUnguarded(span));
                };
                let from = self
                    .builder
                    .type_of(*arg)
                    .and_then(|t| self.leaf_repr_of_ty(t))
                    .ok_or(LowerError::IntegerUnguarded(span))?;
                return Ok(vec![self.guard_fit(*arg, from, ty, span)?]);
            }
            IntLeaf::Op(op, arity) => (op, arity),
        };
        let refusals = op.refusals(ty.signed);
        if refusals.is_empty() {
            return Ok(args);
        }
        let bound: Vec<ExprId> = args
            .into_iter()
            .map(|arg| self.bind_operand(arg, span))
            .collect();
        for &why in refusals {
            let (a, b) = match (arity, bound.as_slice()) {
                (Arity::Binary, &[a, b]) => (self.reread(a, span), self.reread(b, span)),
                (Arity::Negation, &[a]) => (self.typed_zero(ty, a, span), self.reread(a, span)),
                _ => return Err(LowerError::IntegerUnguarded(span)),
            };
            let refused = self.scalar_test(ScalarBinOp::Refuses(op, why), ty, (a, b), span);
            self.raise_if(refused, why, span)?;
        }
        Ok(bound
            .into_iter()
            .map(|arg| self.reread(arg, span))
            .collect())
    }

    /// `value`, of integer type `from`, carried into integer type `to` and
    /// guarded: a value `to` does not hold raises `IntegerBound::Overflow`. A
    /// literal the checker admitted fits, and a float pair is no integer
    /// conversion, so both pass as they are.
    pub(super) fn guard_fit(
        &mut self,
        value: ExprId,
        from: LeafRepr,
        to: LeafRepr,
        span: Span,
    ) -> Result<ExprId, LowerError> {
        let (Some((flo, fhi)), Some((tlo, thi))) = (from.int_range(), to.int_range()) else {
            return Ok(value);
        };
        if (tlo <= flo && fhi <= thi) || matches!(self.builder.expr(value).kind, ExprKind::Const(_))
        {
            return Ok(value);
        }
        let bound = self.bind_operand(value, span);
        // Each bound of `to` that lies inside `from`'s range is a value of
        // `from`, compared in `from`'s own signedness.
        for (inside, test, limit) in [
            (tlo > flo, ScalarBinOp::Lt, tlo),
            (thi < fhi, ScalarBinOp::Gt, thi),
        ] {
            if !inside {
                continue;
            }
            let bits = from
                .hold(limit)
                .map_err(|_| LowerError::IntegerUnguarded(span))?;
            let limit = self
                .builder
                .alloc(ExprKind::Const(ConstVal::Int { bits, ty: from }), span);
            if let Some(t) = self.builder.type_of(bound).cloned() {
                self.builder.record_type(limit, t);
            }
            let a = self.reread(bound, span);
            let refused = self.scalar_test(test, from, (a, limit), span);
            self.raise_if(refused, IntRefusal::Overflow, span)?;
        }
        Ok(self.reread(bound, span))
    }

    /// A truth word: `a op b` at `ty`.
    fn scalar_test(
        &mut self,
        op: ScalarBinOp,
        ty: LeafRepr,
        (a, b): (ExprId, ExprId),
        span: Span,
    ) -> ExprId {
        let test = self
            .builder
            .alloc(ExprKind::ScalarOp { op, ty, a, b }, span);
        let bool_ty = self.builder.bool_ty();
        self.builder.record_type(test, bool_ty);
        test
    }

    /// Bind one lowered operand to a temp, so the test and the call read one
    /// evaluation. Returns a reference to the temp, typed as the operand.
    pub(super) fn bind_operand(&mut self, arg: ExprId, span: Span) -> ExprId {
        let ty = self.builder.type_of(arg).cloned();
        let tmp = self.bind_temp(arg, span);
        let r = self.local_ref(tmp, span);
        if let Some(ty) = ty {
            self.builder.record_type(r, ty);
        }
        r
    }

    /// A fresh reference to the same local an operand reference names, typed
    /// alike — every use reads its own node.
    fn reread(&mut self, arg: ExprId, span: Span) -> ExprId {
        let kind = self.builder.expr(arg).kind.clone();
        let ty = self.builder.type_of(arg).cloned();
        let r = self.builder.alloc(kind, span);
        if let Some(ty) = ty {
            self.builder.record_type(r, ty);
        }
        r
    }

    /// The zero of `ty`, the left operand a negation `0 - a` subtracts from,
    /// typed as `a`.
    fn typed_zero(&mut self, ty: LeafRepr, a: ExprId, span: Span) -> ExprId {
        let zero = self
            .builder
            .alloc(ExprKind::Const(ConstVal::Int { bits: 0, ty }), span);
        if let Some(t) = self.builder.type_of(a).cloned() {
            self.builder.record_type(zero, t);
        }
        zero
    }

    /// Branch on `refused`: the refused path calls the `Bounds` raise for
    /// `why` and hands it to the post-call check (the fall-through Traps,
    /// because the callee always raises); the lawful path becomes the current
    /// block. Inside a defer the check leaves the defer body, so the guarded
    /// instruction never runs on the refused operands there either.
    fn raise_if(&mut self, refused: ExprId, why: IntRefusal, span: Span) -> Result<(), LowerError> {
        let target = self
            .bounds_facts
            .integer_target(why)
            .ok_or(LowerError::IntegerUnguarded(span))?;
        let raise = self.builder.create_block(span);
        let lawful = self.builder.create_block(span);
        let cur = self.current;
        self.builder.terminate(
            cur,
            Terminator::Branch {
                cond: refused,
                then_block: raise,
                else_block: lawful,
            },
        );
        self.current = raise;
        self.emit_bound_raise(target, span)?;
        self.current = lawful;
        Ok(())
    }

    /// In the current (refused) block: call the `Bounds` raise `target` and
    /// hand it to the post-call check; the fall-through Traps, because the
    /// callee always raises. The one tail every compiler-lowered guard ends
    /// in (the integer guard here, the list index guard in `list_len`).
    ///
    /// A guard in a fn the may-raise closure left out would raise past every
    /// caller's check, so it is [`LowerError::GuardOutsideMayRaise`]: the
    /// closure's seed is read before the type check (`raise.rs`), and a site
    /// its reading misses is loud here instead of a pending raise nobody
    /// checks.
    pub(super) fn emit_bound_raise(&mut self, target: FnId, span: Span) -> Result<(), LowerError> {
        if let Some(f) = self.self_fn
            && !self.raise_facts.fn_may_raise(f)
        {
            return Err(LowerError::GuardOutsideMayRaise(span));
        }
        let callee = self.builder.alloc(
            ExprKind::Ref(hir::Resolution::Item(hir::ItemRef::Fn(target))),
            span,
        );
        let call = self.builder.alloc(
            ExprKind::Call {
                callee,
                args: Vec::new(),
            },
            span,
        );
        self.push_stmt(StmtKind::Expr(call), span);
        self.emit_post_call_check(span)?;
        self.builder.terminate(self.current, Terminator::Trap);
        Ok(())
    }

    /// The operands `ids`, lowered in source order: every one but the last is
    /// sequenced ([`Self::sequence_operand`]). Returned in `ids`' own order.
    pub(super) fn lower_operands(&mut self, ids: &[HirExprId]) -> Result<Vec<ExprId>, LowerError> {
        let mut order: Vec<usize> = (0..ids.len()).collect();
        order.sort_by_key(|&i| self.hir.expr(ids[i]).span.start);
        let mut lowered = vec![None; ids.len()];
        for (n, &i) in order.iter().enumerate() {
            let value = self.lower_expr(ids[i])?;
            lowered[i] = Some(if n + 1 < order.len() {
                self.sequence_operand(value, self.hir.expr(ids[i]).span)
            } else {
                value
            });
        }
        Ok(lowered.into_iter().flatten().collect())
    }

    /// An operand that a later sibling must not overtake: a scalar call is
    /// bound here, so it runs before anything the next operand emits. Every
    /// other operand is returned as it is (a read, a constant, a value that
    /// crosses as a frame).
    pub(super) fn sequence_operand(&mut self, value: ExprId, span: Span) -> ExprId {
        let scalar = self
            .builder
            .type_of(value)
            .and_then(|t| self.leaf_repr_of_ty(t))
            .is_some();
        if scalar && matches!(self.builder.expr(value).kind, ExprKind::Call { .. }) {
            self.bind_operand(value, span)
        } else {
            value
        }
    }

    /// The value of the call `id` (lowered from `hid`), followed by the raise
    /// check: bound, checked, and read back. A `Unit` call has no value to
    /// bind; it runs as a statement and yields the `Unit` dummy.
    pub(super) fn checked_call(
        &mut self,
        id: ExprId,
        hid: HirExprId,
    ) -> Result<ExprId, LowerError> {
        let span = self.hir.expr(hid).span;
        if matches!(self.types.types.get(&hid), Some(Ty::Unit)) {
            self.push_stmt(StmtKind::Expr(id), span);
            self.emit_post_call_check(span)?;
            let dummy = self.int_const(0, span);
            self.record_type(dummy, hid);
            return Ok(dummy);
        }
        let tmp = self.bind_temp(id, span);
        self.emit_post_call_check(span)?;
        let r = self.local_ref(tmp, span);
        self.record_type(r, hid);
        Ok(r)
    }
}
