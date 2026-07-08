//! Binary-operator lowering — the scalar **primitive-op fold** (the concern
//! split out of `lower.rs` so the file stays under the R3 per-crate cap when A3
//! added the float tier).
//!
//! A HIR `BinaryOp` lowers by a **type-directed** fold, in one order of
//! precedence:
//!
//! 1. a **String-typed `+`** desugars whole (LC4, [`Lowering::lower_string_concat`]);
//! 2. a **float-typed** op (A3) folds to the primitive [`ExprKind::FloatOp`]
//!    (`fadd`/`fsub`/`fmul`/`fdiv` / ordered `fcmp`) — the SAME mechanism as
//!    the integer fold, one tier up, and **not** a floor leaf
//!    (`plan_values.md` §3a/A3);
//! 3. an **integer-scalar** op folds to the primitive [`ExprKind::IntOp`];
//! 4. anything else stays the transitional [`ExprKind::BinaryOp`] (a String
//!    `==`, an operator in an untyped mock body), which codegen dispatches by
//!    operand shape.
//!
//! The fold is **synthesis-only**: the LC1 type side-table decides, never an
//! operand-shape guess. No operator is a floor intrinsic — the scalar
//! arithmetic tier maps 1:1 onto a single Cranelift op, exactly like the
//! integer tier, so the floor ISA row-set does not grow.

use ck_hir::{self as hir, ExprId as HirExprId};
use ck_types::{Primitive, Ty};

use crate::floor_ir::{ExprId, ExprKind, FloatBinOp, IntBinOp};
use crate::layout::FloatWidth;

use super::{LowerError, Lowering};

impl Lowering<'_> {
    /// Dispatch a binary operator (see the module docs): a **String-typed `+`**
    /// desugars whole ([`Self::lower_string_concat`] — it owns its own blocks
    /// and returns its `StrValue` result); every other operator folds to a
    /// primitive `FloatOp` / `IntOp` or stays transitional ([`Self::lower_binary`]).
    pub(super) fn lower_binary_expr(
        &mut self,
        hid: HirExprId,
        op: hir::BinOp,
        lhs: HirExprId,
        rhs: HirExprId,
    ) -> Result<ExprId, LowerError> {
        if op == hir::BinOp::Add && self.is_string_typed(hid) {
            return self.lower_string_concat(hid, lhs, rhs);
        }
        // A mixed-union `==`/`!=` would word-compare frame POINTERS — an
        // honest error until the structural-equality stone (`equals_struct`);
        // an all-bare union's `==` keeps its transitional tag compare.
        if matches!(op, hir::BinOp::Eq | hir::BinOp::Ne) {
            self.reject_payload_value(lhs)?;
            self.reject_payload_value(rhs)?;
        }
        let span = self.hir.expr(hid).span;
        let kind = self.lower_binary(hid, op, lhs, rhs)?;
        let id = self.builder.alloc(kind, span);
        self.record_type(id, hid);
        Ok(id)
    }

    /// Lower a binary operator to its primitive scalar op, or keep the
    /// transitional [`ExprKind::BinaryOp`].
    ///
    /// - **Float tier (A3):** when an operand is a float width, `+ - * / == <
    ///   …` fold to [`ExprKind::FloatOp`] — the type-directed primitive-op fold,
    ///   the float sibling of the integer fold below (`Div` folds: floats have
    ///   native `fdiv`).
    /// - `-` `*` `!=` `<` `>` `<=` `>=` fold to `IntOp` unconditionally: no
    ///   codegen path ever shape-dispatched them, so the primitive form is 1:1.
    /// - `+` folds iff the node's own checked type is `Int` (an *untyped* `+`
    ///   is the mock sliver's concat candidate — the arena walk's honesty).
    /// - `==` folds iff *both operands* check integer-scalar (`Int` / `Bool`):
    ///   a `String` `==` byte-compares, a variant `==` compares tags via the
    ///   transitional operand-shape path.
    /// - `/` `%` `and` `or` never fold to an integer op (no primitive) — the
    ///   transitional node is rejected by codegen exactly as before.
    fn lower_binary(
        &mut self,
        hid: HirExprId,
        op: hir::BinOp,
        lhs: HirExprId,
        rhs: HirExprId,
    ) -> Result<ExprKind, LowerError> {
        // The float-scalar primitive-op tier (A3): type-directed on the
        // operand widths, exactly like the integer fold — never a floor leaf.
        if let Some(fop) = float_binop(op)
            && (self.is_float_typed(lhs) || self.is_float_typed(rhs))
        {
            let (a, b) = (self.lower_expr(lhs)?, self.lower_expr(rhs)?);
            return Ok(ExprKind::FloatOp { op: fop, a, b });
        }
        let folded = match op {
            hir::BinOp::Sub => Some(IntBinOp::Sub),
            hir::BinOp::Mul => Some(IntBinOp::Mul),
            hir::BinOp::Ne => Some(IntBinOp::Ne),
            hir::BinOp::Lt => Some(IntBinOp::Lt),
            hir::BinOp::Gt => Some(IntBinOp::Gt),
            hir::BinOp::Le => Some(IntBinOp::Le),
            hir::BinOp::Ge => Some(IntBinOp::Ge),
            hir::BinOp::Add if self.is_int_typed(hid) => Some(IntBinOp::Add),
            hir::BinOp::Eq if self.is_scalar_typed(lhs) && self.is_scalar_typed(rhs) => {
                Some(IntBinOp::Eq)
            }
            _ => None,
        };
        let (a, b) = (self.lower_expr(lhs)?, self.lower_expr(rhs)?);
        Ok(match folded {
            Some(op) => ExprKind::IntOp { op, a, b },
            None => ExprKind::BinaryOp { op, lhs: a, rhs: b },
        })
    }

    /// Whether the checker recorded an `Int` type for `hid`.
    fn is_int_typed(&self, hid: HirExprId) -> bool {
        matches!(
            self.types.types.get(&hid),
            Some(Ty::Primitive(Primitive::Int | Primitive::I64))
        )
    }

    /// Whether the checker recorded a `String` type for `hid` — the LC4
    /// concat-desugar trigger (synthesis-only: the side-table decides, never
    /// an operand-shape guess; the untyped mock sliver stays transitional).
    fn is_string_typed(&self, hid: HirExprId) -> bool {
        matches!(
            self.types.types.get(&hid),
            Some(Ty::String | Ty::EmptyString)
        )
    }

    /// Whether the checker recorded a one-word integer-scalar type (`Int` /
    /// `Bool`) for `hid` — the operand shapes an `==` / `+` folds to a plain
    /// integer op over.
    fn is_scalar_typed(&self, hid: HirExprId) -> bool {
        matches!(
            self.types.types.get(&hid),
            Some(Ty::Primitive(
                Primitive::Int | Primitive::I64 | Primitive::Bool
            ))
        )
    }

    /// Whether the checker recorded a **float** type (`f8`/`f16`/`f32`/`f64`)
    /// for `hid` — the A3 float-fold trigger. Membership lives on the type
    /// ([`Primitive::is_float`]), so a new float width is a one-file edit.
    fn is_float_typed(&self, hid: HirExprId) -> bool {
        matches!(self.types.types.get(&hid), Some(Ty::Primitive(p)) if p.is_float())
    }

    /// The float width a literal / value node was pinned to by the checker
    /// (`F64` default; `F32` via a value turbofish) — the width the `Float`
    /// [`crate::floor_ir::ConstVal`] carries. A non-float / untyped node
    /// defaults to `F64` (defensive: `lower_lit` only calls this on a `Float`
    /// literal, which the checker always pins to a float primitive).
    pub(super) fn float_width(&self, hid: HirExprId) -> FloatWidth {
        match self.types.types.get(&hid) {
            Some(Ty::Primitive(p)) => FloatWidth::from_primitive(*p).unwrap_or(FloatWidth::F64),
            _ => FloatWidth::F64,
        }
    }
}

/// Map a HIR binary operator to its float primitive op, or `None` for an
/// operator with no native float instruction (`%`, `and`, `or`). Unlike the
/// integer fold, `/` maps (floats have `fdiv`).
fn float_binop(op: hir::BinOp) -> Option<FloatBinOp> {
    Some(match op {
        hir::BinOp::Add => FloatBinOp::Add,
        hir::BinOp::Sub => FloatBinOp::Sub,
        hir::BinOp::Mul => FloatBinOp::Mul,
        hir::BinOp::Div => FloatBinOp::Div,
        hir::BinOp::Eq => FloatBinOp::Eq,
        hir::BinOp::Ne => FloatBinOp::Ne,
        hir::BinOp::Lt => FloatBinOp::Lt,
        hir::BinOp::Gt => FloatBinOp::Gt,
        hir::BinOp::Le => FloatBinOp::Le,
        hir::BinOp::Ge => FloatBinOp::Ge,
        _ => return None,
    })
}
