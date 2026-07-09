//! Binary-operator lowering — the scalar **primitive-op fold** (the concern
//! split out of `lower.rs` so the file stays under the R3 per-crate cap when A3
//! added the float tier).
//!
//! A HIR `BinaryOp` lowers by a **type-directed** fold, in one order of
//! precedence:
//!
//! 1. a **String-typed `+`** desugars whole (LC4, [`Lowering::lower_string_concat`]);
//! 2. a **float-typed** op (A3) folds to the generic primitive
//!    [`ExprKind::ScalarOp`] tagged with the float [`crate::layout::ScalarTy`]
//!    (`fadd`/`fsub`/`fmul`/`fdiv` / ordered `fcmp`) — the SAME node and
//!    mechanism as the integer fold, one tag apart, and **not** a floor leaf
//!    (`plan_values.md` §3a/A3/B0);
//! 3. an **integer-scalar** op folds to the same [`ExprKind::ScalarOp`] tagged
//!    `Int`;
//! 4. anything else stays the transitional [`ExprKind::BinaryOp`] (a String
//!    `==`, an operator in an untyped mock body), which codegen dispatches by
//!    operand shape.
//!
//! The fold is **synthesis-only**: the LC1 type side-table decides, never an
//! operand-shape guess. No operator is a floor intrinsic — the scalar
//! arithmetic tier maps 1:1 onto a single Cranelift op, exactly like the
//! integer tier, so the floor ISA row-set does not grow.

use ck_hir::{self as hir, ExprId as HirExprId, Resolution};
use ck_types::{Primitive, Ty};

use crate::floor_ir::{ConstVal, ExprId, ExprKind, ScalarBinOp, Terminator};
use crate::layout::ScalarTy;

use super::{LowerError, Lowering};

impl Lowering<'_> {
    /// Dispatch a binary operator (see the module docs): a **String-typed `+`**
    /// desugars whole ([`Self::lower_string_concat`] — it owns its own blocks
    /// and returns its `StrValue` result); every other operator folds to a
    /// generic primitive `ScalarOp` or stays transitional ([`Self::lower_binary`]).
    pub(super) fn lower_binary_expr(
        &mut self,
        hid: HirExprId,
        op: hir::BinOp,
        lhs: HirExprId,
        rhs: HirExprId,
    ) -> Result<ExprId, LowerError> {
        // Value-logical `&&` / `||` (B6a) short-circuit via the EXISTING branch
        // tier (`a && b` ≡ `if a then b else false`; `a || b` ≡ `if a then true
        // else b`) — the RHS is evaluated only on the non-deciding side. NOT a
        // floor leaf; reuses the same `Branch`/merge-block CFG `match` lowers to.
        if matches!(op, hir::BinOp::AndAnd | hir::BinOp::OrOr) {
            return self.lower_short_circuit(hid, op, lhs, rhs);
        }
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

    /// Short-circuit a value-logical `&&` / `||` (B6a) into the branch CFG the
    /// module doc describes — the SAME `Branch` + merge-block-param mechanism
    /// [`Self::lower_match`] builds, never a new control-flow form and never a
    /// floor leaf. `a && b` ≡ `if a then b else false`; `a || b` ≡ `if a then
    /// true else b`, so exactly one side evaluates the RHS and the other is a
    /// `Bool` constant — the RHS's effects fire ONLY on the deciding branch
    /// (observable short-circuit). Splits the current block; on return the
    /// current block is the merge, whose one param carries the result.
    fn lower_short_circuit(
        &mut self,
        hid: HirExprId,
        op: hir::BinOp,
        lhs: HirExprId,
        rhs: HirExprId,
    ) -> Result<ExprId, LowerError> {
        let span = self.hir.expr(hid).span;
        let and = op == hir::BinOp::AndAnd;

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

        // `&&`: RHS on the `then` side, `false` on `else`.
        // `||`: `true` on the `then` side, RHS on `else`.
        self.current = then_block;
        let then_val = if and {
            self.lower_expr(rhs)?
        } else {
            self.const_bool(true, span)
        };
        let then_exit = self.current;

        self.current = else_block;
        let else_val = if and {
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

    /// A `Bool` constant (the eager side of a short-circuit, or the `false`
    /// operand of a value-logical `!`), typed `Bool` so codegen materializes it
    /// as the 1-byte `I8` truth word.
    pub(super) fn const_bool(&mut self, value: bool, span: ck_span::Span) -> ExprId {
        let id = self
            .builder
            .alloc(ExprKind::Const(ConstVal::Bool(value)), span);
        self.builder.record_type(id, Ty::Primitive(Primitive::Bool));
        id
    }

    /// Lower a binary operator to the generic primitive [`ExprKind::ScalarOp`]
    /// (tagged with the operation's [`ScalarTy`]), or keep the transitional
    /// [`ExprKind::BinaryOp`].
    ///
    /// - **Float tier (A3):** when an operand is a float, `+ - * / == < …` fold
    ///   to a float-tagged `ScalarOp` — the type-directed primitive-op fold
    ///   (`Div` folds: floats have native `fdiv`).
    /// - `-` `*` `!=` `<` `>` `<=` `>=` fold to an `Int`-tagged `ScalarOp`
    ///   unconditionally: no codegen path ever shape-dispatched them, so the
    ///   primitive form is 1:1. (The integer widths stay `Int`-tagged =
    ///   signed-`i64` behavior, exactly as before B0; the B1 integer tier
    ///   refines the tag additively.)
    /// - `+` folds iff the node's own checked type is `Int` (an *untyped* `+`
    ///   is the mock sliver's concat candidate — the arena walk's honesty).
    /// - `==` folds iff *both operands* check word-width integer (`Int` / `I64`):
    ///   a `Bool` (B4) / `Char` (B3) `==` folds through its own scalar tier above
    ///   (its genuine sub-word tag), a `String` `==` byte-compares, and a variant
    ///   `==` compares tags via the transitional operand-shape path.
    /// - `/` `%` `and` `or` (integer) never fold (no primitive) — the
    ///   transitional node is rejected by codegen exactly as before.
    fn lower_binary(
        &mut self,
        hid: HirExprId,
        op: hir::BinOp,
        lhs: HirExprId,
        rhs: HirExprId,
    ) -> Result<ExprKind, LowerError> {
        // The float-scalar primitive-op tier (A3): type-directed on the operand
        // types — the same generic node as the integer fold, one tag apart.
        if let Some(sop) = scalar_binop(op)
            && let Some(ty) = self.float_operand_ty(lhs, rhs)
        {
            let (a, b) = (self.lower_expr(lhs)?, self.lower_expr(rhs)?);
            return Ok(ExprKind::ScalarOp { op: sop, ty, a, b });
        }
        // The **distinct sub-word scalar** comparison tier (`Char` B3, `Bool`
        // B4): these primitives carry equality/ordering but NO arithmetic, so
        // ONLY a comparison folds — to a `ScalarOp` tagged with the operand's own
        // scalar tag (an unsigned `icmp` at its genuine sub-word repr, never an
        // `Int` word). A char/bool `+`/`-`/… never folds; logical `&&`/`||`/`!`
        // are the bitwise slice's (B6) concern. Same generic node as the
        // int/float folds, one tag apart.
        if let Some(sop) = scalar_binop(op)
            && sop.is_comparison()
            && let Some(ty) = self.distinct_scalar_cmp_ty(lhs, rhs)
        {
            let (a, b) = (self.lower_expr(lhs)?, self.lower_expr(rhs)?);
            return Ok(ExprKind::ScalarOp { op: sop, ty, a, b });
        }
        let folded = match op {
            hir::BinOp::Sub => Some(ScalarBinOp::Sub),
            hir::BinOp::Mul => Some(ScalarBinOp::Mul),
            hir::BinOp::Ne => Some(ScalarBinOp::Ne),
            hir::BinOp::Lt => Some(ScalarBinOp::Lt),
            hir::BinOp::Gt => Some(ScalarBinOp::Gt),
            hir::BinOp::Le => Some(ScalarBinOp::Le),
            hir::BinOp::Ge => Some(ScalarBinOp::Ge),
            hir::BinOp::Add if self.is_int_typed(hid) => Some(ScalarBinOp::Add),
            hir::BinOp::Eq if self.is_scalar_typed(lhs) && self.is_scalar_typed(rhs) => {
                Some(ScalarBinOp::Eq)
            }
            _ => None,
        };
        let (a, b) = (self.lower_expr(lhs)?, self.lower_expr(rhs)?);
        Ok(match folded {
            Some(op) => ExprKind::ScalarOp {
                op,
                ty: ScalarTy::Int,
                a,
                b,
            },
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

    /// The scalar tag a **distinct sub-word scalar's** comparison folds to when
    /// BOTH operands share it — `Char` (B3, §3c, over its 4-byte `I32` code
    /// point), `Bool` (B4, §2, over its 1-byte `I8` truth word), or `Bit` (B5,
    /// over its 1-byte `I8` word). These are distinct primitives with
    /// equality/ordering but no arithmetic, so their comparison must fold to
    /// their OWN tag (an unsigned `icmp` at the genuine sub-word repr), never as
    /// an `Int` word, and a `bit`/`Bool` mismatch never folds (each compares only
    /// against its own type). `None` when the operands are not both the same such
    /// scalar (the caller falls to the int/transitional path). One place for the
    /// whole distinct-scalar comparison family.
    fn distinct_scalar_cmp_ty(&self, lhs: HirExprId, rhs: HirExprId) -> Option<ScalarTy> {
        match (self.prim_ty(lhs), self.prim_ty(rhs)) {
            (Some(Primitive::Char), Some(Primitive::Char)) => Some(ScalarTy::Char),
            (Some(Primitive::Bool), Some(Primitive::Bool)) => Some(ScalarTy::Bool),
            // B5: a `bit` compares only against a `bit` (never a `Bool`), folding
            // to a `Bit`-tagged unsigned `icmp` over its genuine 1-byte word.
            (Some(Primitive::Bit), Some(Primitive::Bit)) => Some(ScalarTy::Bit),
            _ => None,
        }
    }

    /// The [`Primitive`] the checker recorded for `hid`, or `None` for a
    /// non-primitive / untyped node.
    fn prim_ty(&self, hid: HirExprId) -> Option<Primitive> {
        match self.types.types.get(&hid) {
            Some(Ty::Primitive(p)) => Some(*p),
            _ => None,
        }
    }

    /// Whether the checker recorded a word-width integer-scalar type (`Int` /
    /// `I64`) for `hid` — the operand shapes an `==` folds to a plain `Int`-
    /// tagged op over. A `Bool` (B4) / `Char` (B3) is a distinct scalar with its
    /// own tag; its comparison folds through its own tier above, not here.
    fn is_scalar_typed(&self, hid: HirExprId) -> bool {
        matches!(
            self.types.types.get(&hid),
            Some(Ty::Primitive(Primitive::Int | Primitive::I64))
        )
    }

    /// The **float scalar tag** the operation runs at when at least one operand
    /// is float-typed (`f8`/`f16`/`f32`/`f64`), else `None` (a pure-integer /
    /// untyped op). The A3 float-fold trigger — membership lives on the type
    /// ([`Primitive::is_float`]), so a new float width is a one-file edit. Reads
    /// whichever operand is float-typed (they agree post-check; a defensive
    /// `F64` covers a checker-less sliver).
    fn float_operand_ty(&self, lhs: HirExprId, rhs: HirExprId) -> Option<ScalarTy> {
        let ty = self.float_ty_of(lhs).or_else(|| self.float_ty_of(rhs))?;
        Some(ty)
    }

    /// The float [`ScalarTy`] the checker recorded for `hid`, or `None` when the
    /// node is not float-typed.
    fn float_ty_of(&self, hid: HirExprId) -> Option<ScalarTy> {
        match self.types.types.get(&hid) {
            Some(Ty::Primitive(p)) if p.is_float() => ScalarTy::from_primitive(*p),
            _ => None,
        }
    }

    /// The float scalar tag a literal / value node was pinned to by the checker
    /// (`F64` default; `F32` via a value turbofish) — the tag the `Float`
    /// [`crate::floor_ir::ConstVal`] carries. A non-float / untyped node
    /// defaults to `F64` (defensive: `lower_lit` only calls this on a `Float`
    /// literal, which the checker always pins to a float primitive).
    pub(super) fn lit_float_ty(&self, hid: HirExprId) -> ScalarTy {
        self.float_ty_of(hid).unwrap_or(ScalarTy::F64)
    }

    /// The scalar [`ScalarTy`] an **int literal** node was pinned to by the
    /// checker (`Int` default; a narrow width — `u8`/`i16`/… — via a value
    /// turbofish, `21::<u8>`; or `bit`, B5, via `1::<bit>` / `let i: bit = 1`) —
    /// the width the `Int` [`crate::floor_ir::ConstVal`] carries so codegen emits
    /// `iconst` at the genuine machine width (B2), never an i64 flatten. The int
    /// twin of [`Self::lit_float_ty`]. The guard is
    /// [`Primitive::accepts_int_literal`] (the whole int family PLUS `bit`) —
    /// exactly the primitives an int literal pins to — so a `bit` literal folds
    /// to `ScalarTy::Bit`, not the `Int` default. A non-pinning / untyped node
    /// (or a variant-tag literal the checker left as `Int`) defaults to
    /// `ScalarTy::Int`.
    pub(super) fn lit_int_ty(&self, hid: HirExprId) -> ScalarTy {
        match self.types.types.get(&hid) {
            Some(Ty::Primitive(p)) if p.accepts_int_literal() => {
                ScalarTy::from_primitive(*p).unwrap_or(ScalarTy::Int)
            }
            _ => ScalarTy::Int,
        }
    }
}

/// Map a HIR binary operator to its scalar primitive op, or `None` for an
/// operator with no native scalar instruction (`%`, `and`, `or`). `/` maps
/// (floats have native `fdiv`; the integer fold separately declines `Div`).
fn scalar_binop(op: hir::BinOp) -> Option<ScalarBinOp> {
    Some(match op {
        hir::BinOp::Add => ScalarBinOp::Add,
        hir::BinOp::Sub => ScalarBinOp::Sub,
        hir::BinOp::Mul => ScalarBinOp::Mul,
        hir::BinOp::Div => ScalarBinOp::Div,
        hir::BinOp::Eq => ScalarBinOp::Eq,
        hir::BinOp::Ne => ScalarBinOp::Ne,
        hir::BinOp::Lt => ScalarBinOp::Lt,
        hir::BinOp::Gt => ScalarBinOp::Gt,
        hir::BinOp::Le => ScalarBinOp::Le,
        hir::BinOp::Ge => ScalarBinOp::Ge,
        _ => return None,
    })
}
