//! The **scalar-tier vocabulary** of the Floor IR: the immediate constant
//! ([`ConstVal`]) and the two primitive-operator sets ([`IntBinOp`] /
//! [`FloatBinOp`]) the pass folds a typed-scalar HIR `BinaryOp` into. Split out
//! of `floor_ir.rs` so the module stays under the R3 per-crate file-LoC cap
//! when A3 added the float operator set.
//!
//! Both operator sets are the **primitive-op tier** — each variant maps 1:1
//! onto a single Cranelift instruction (`iadd`/`fadd`/…), NOT a floor
//! intrinsic — so the floor ISA row-set does not grow.

use crate::layout::FloatWidth;

/// An immediate scalar constant — the value is **on the node** (folded from
/// source by the pass), never re-read from a span downstream.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ConstVal {
    /// One `i64` word — a parsed `Int` literal, or a variant tag the pass
    /// folded from the driver's [`crate::VariantFacts`] table.
    Int(i64),
    /// One `i8` word (`0` / `1`) — a `Bool` pattern constant (`true` / `false`
    /// arms compare against the scrutinee's `i8` comparison result).
    Bool(bool),
    /// A `String` literal's decoded (escape-processed) text. Codegen defines it
    /// as read-only data and materializes the `(ptr, len)` pair.
    Str(Box<str>),
    /// One IEEE float word — a parsed `Float` literal (A3), its value carried
    /// as the `f64` **bit pattern** (`bits`, so [`ConstVal`] stays `Eq`) and
    /// the [`FloatWidth`] it was pinned to. Codegen materializes it as a single
    /// `f64const` / `f32const`; the primitive-op tier, no floor leaf.
    Float {
        /// The literal's value, as its `f64` bit pattern (`f64::to_bits`).
        bits: u64,
        /// The pinned float width (`F64` default; `F32` via turbofish).
        width: FloatWidth,
    },
}

/// The closed integer-operator set of the primitive scalar tier — exactly the
/// ops that map 1:1 onto a Cranelift instruction (`iadd` / `isub` / `imul` /
/// `icmp`). The pass folds a typed-scalar HIR `BinaryOp` into this; an operator
/// outside the set (or over non-scalar / untyped operands) stays the
/// transitional [`ExprKind::BinaryOp`](crate::floor_ir::ExprKind::BinaryOp).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum IntBinOp {
    Add,
    Sub,
    Mul,
    Eq,
    Ne,
    Lt,
    Gt,
    Le,
    Ge,
}

/// The closed float-operator set of the primitive scalar tier (A3) — the
/// `f*`-family sibling of [`IntBinOp`], each mapping 1:1 onto a native
/// Cranelift float instruction (`fadd`/`fsub`/`fmul`/`fdiv` for arithmetic,
/// ordered `fcmp` for the comparisons). The pass folds a **float-typed** HIR
/// `BinaryOp` into this by the SAME type-directed mechanism the integer fold
/// uses (`plan_values.md` §3a/A3). This is the **primitive-op tier, never a
/// floor leaf** — the ISA row-set does not grow. Unlike [`IntBinOp`], `Div`
/// folds (floats have native `fdiv`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FloatBinOp {
    Add,
    Sub,
    Mul,
    Div,
    Eq,
    Ne,
    Lt,
    Gt,
    Le,
    Ge,
}

impl FloatBinOp {
    /// Whether this op is a comparison (`fcmp` → an `i8` Bool word) rather than
    /// arithmetic (`fadd`/… → a float word of the operand width). The frame
    /// repr of a [`ExprKind::FloatOp`](crate::floor_ir::ExprKind::FloatOp)
    /// depends on it (`crate::layout`).
    #[must_use]
    pub const fn is_comparison(self) -> bool {
        matches!(
            self,
            Self::Eq | Self::Ne | Self::Lt | Self::Gt | Self::Le | Self::Ge
        )
    }
}
