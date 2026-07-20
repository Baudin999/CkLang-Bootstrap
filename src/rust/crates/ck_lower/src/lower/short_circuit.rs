//! Short-circuit lowering for the value-logical `&&` / `||` — plus the two
//! small leaf-repr readers `lower.rs` shares. Split from `lower.rs` so it stays
//! under the R3 per-file cap.
//!
//! Every ARITHMETIC / COMPARISON / BITWISE operator is now an ordinary
//! `MethodCall` (operators B2): its trait impl (`Prelude.ck`) bottoms out in
//! `Floor.*`, so it reaches machine code through the direct-call path with no
//! operator node and no compiler-side fold. The ONLY operators that keep a
//! lowering here are `&&` / `||` — witness-less, `if`-bodied, so they carry no
//! trait method to dispatch to. They short-circuit through the generic
//! `Branch`/merge-block CFG (`plan_operators.md` §4: "they lower like any
//! `if`") — never a floor leaf, never a `hir::BinOp`.

use ck_hir::{ExprId as HirExprId, LeafRepr, Resolution};
use ck_types::Ty;

use crate::floor_ir::{ConstVal, ExprId, ExprKind, Terminator};

use super::{LowerError, Lowering};

impl Lowering<'_> {
    /// Short-circuit a value-logical `&&` / `||` into the branch CFG — the SAME
    /// `Branch` + merge-block-param mechanism [`Lowering::lower_match`] builds,
    /// never a new control-flow form and never a floor leaf. `then_is_rhs`
    /// (read from the operator's `if` body in `Operators.ck`, never hard-coded)
    /// selects which side evaluates the RHS: `&&` (`if a { b } else { false }`)
    /// puts `b` on the `then` side and the `false` constant on the `else` side;
    /// `||` (`if a { true } else { b }`) the reverse — so exactly one side
    /// evaluates the RHS (its effects fire ONLY on the deciding branch:
    /// observable short-circuit). Splits the current block; on return the
    /// current block is the merge, whose one param carries the result.
    pub(super) fn lower_short_circuit(
        &mut self,
        hid: HirExprId,
        then_is_rhs: bool,
        lhs: HirExprId,
        rhs: HirExprId,
    ) -> Result<ExprId, LowerError> {
        let span = self.hir.expr(hid).span;

        // Evaluate the guard (LHS) in the current block, then two-way branch.
        let cond = self.lower_expr(lhs)?;
        let entry = self.current;
        let then_block = self.builder.create_block(span);
        let else_block = self.builder.create_block(span);
        self.builder.terminate(
            entry,
            Terminator::Branch {
                cond,
                then_block,
                else_block,
            },
        );

        self.current = then_block;
        let then_val = if then_is_rhs {
            self.lower_expr(rhs)?
        } else {
            self.const_bool(true, span)
        };
        let then_exit = self.current;

        self.current = else_block;
        let else_val = if then_is_rhs {
            self.const_bool(false, span)
        } else {
            self.lower_expr(rhs)?
        };
        let else_exit = self.current;

        // The merge, created LAST so its id exceeds every RHS-subtree block that
        // jumps into it (the block-order invariant `match` lowering also holds).
        let merge = self.builder.create_block(span);
        let result_local = self.fresh_local();
        self.builder.add_param(merge, result_local);
        self.builder.terminate(
            then_exit,
            Terminator::Jump {
                block: merge,
                args: vec![then_val],
            },
        );
        self.builder.terminate(
            else_exit,
            Terminator::Jump {
                block: merge,
                args: vec![else_val],
            },
        );
        self.current = merge;
        let result = self
            .builder
            .alloc(ExprKind::Ref(Resolution::Local(result_local)), span);
        self.record_type(result, hid);
        Ok(result)
    }

    /// A `Bool` constant (the eager side of a short-circuit), typed `Bool` so
    /// codegen materializes it as the 1-byte `I8` truth word.
    pub(super) fn const_bool(&mut self, value: bool, span: ck_span::Span) -> ExprId {
        let id = self
            .builder
            .alloc(ExprKind::Const(ConstVal::Bool(value)), span);
        let bool_ty = self.builder.bool_ty();
        self.builder.record_type(id, bool_ty);
        id
    }

    /// The repr of the declared leaf the checker recorded for `hid` (shared with
    /// `lower.rs`'s value-repr classification), or `None` for a non-leaf /
    /// untyped node.
    pub(super) fn leaf_ty_of(&self, hid: HirExprId) -> Option<LeafRepr> {
        self.leaf_id_of(hid).map(|(_, repr)| repr)
    }

    /// Lower an exotic literal (`2026-07-20`) — its `from_literal` const-fold
    /// already produced the representation `bits` (slice 8d-i·b) — as an `Int`
    /// const at the claimed newtype's leaf width. The SAME generic value-type law
    /// a `Char` const rides, so codegen emits ONE `iconst`, no runtime call and no
    /// per-literal arm (`plan_literals` §5). The width is the checker's recorded
    /// leaf repr (the newtype's registered scalar); an unregistered claim never
    /// reaches here (it lowered `Unsupported`).
    pub(super) fn typed_lit_const(&self, hid: HirExprId, bits: i64) -> ExprKind {
        ExprKind::Const(ConstVal::Int {
            bits,
            ty: self.leaf_ty_of(hid).unwrap_or_else(LeafRepr::word_int),
        })
    }

    /// The `(TypeId, LeafRepr)` of the declared leaf the checker recorded for
    /// `hid`, or `None` for a non-leaf / untyped node.
    fn leaf_id_of(&self, hid: HirExprId) -> Option<(ck_hir::TypeId, LeafRepr)> {
        match self.types.types.get(&hid) {
            Some(Ty::Nominal { id, args }) if args.is_empty() => {
                self.builder.leaf_reprs().get(*id).map(|repr| (*id, repr))
            }
            _ => None,
        }
    }
}
