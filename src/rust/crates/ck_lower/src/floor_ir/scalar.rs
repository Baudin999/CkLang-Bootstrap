//! The **scalar-tier vocabulary** of the Floor IR: the immediate constant
//! ([`ConstVal`]) and the one primitive-operator set ([`ScalarBinOp`]) the pass
//! folds a typed-scalar HIR `BinaryOp` into. Split out of `floor_ir.rs` so the
//! module stays under the R3 per-crate file-LoC cap.
//!
//! The operator set is the **primitive-op tier** — each variant maps 1:1 onto a
//! single Cranelift instruction (`iadd`/`fadd`/…), NOT a floor intrinsic — so
//! the floor ISA row-set does not grow. It is a **single** set over both the
//! integer and float classes: the [`ScalarTy`](crate::layout::ScalarTy) tag on
//! the [`ScalarOp`](crate::floor_ir::ExprKind::ScalarOp) node selects the class
//! (float → `fadd`/…/`fcmp`; int → `iadd`/…/`icmp`), so codegen is a mechanical
//! translator with one write-once dispatch — never a per-family node or fn.

use crate::layout::ScalarTy;

/// An immediate scalar constant — the value is **on the node** (folded from
/// source by the pass), never re-read from a span downstream.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ConstVal {
    /// One integer word carrying its **manifest width** (B2) — a parsed integer
    /// literal pinned to its checked [`ScalarTy`] (`21::<u8>` → `U8`; a bare
    /// `21` → `Int`), or a pass/driver-synthesized `Int` word (a variant tag, a
    /// frame offset, a watermark) via [`Self::int_word`]. The width **is** the
    /// value's Cranelift type: codegen emits `iconst` at the tag's machine repr
    /// ([`ScalarTy::clif`]), so a narrow int is a genuine `I8`/`I16`/`I32` — no
    /// i64 flatten. Mirrors [`Self::Float`], whose `ty` already carries its width.
    Int {
        /// The literal's value, as an `i64` (the low bits are the value for a
        /// narrow tag; codegen's `iconst` masks to the tag's repr).
        bits: i64,
        /// The pinned integer tag (`Int` default; a narrow width via turbofish).
        ty: ScalarTy,
    },
    /// One `i8` word (`0` / `1`) — a `Bool` pattern constant (`true` / `false`
    /// arms compare against the scrutinee's `i8` comparison result).
    Bool(bool),
    /// A `String` literal's decoded (escape-processed) text. Codegen defines it
    /// as read-only data and materializes the `(ptr, len)` pair.
    Str(Box<str>),
    /// One IEEE float word — a parsed `Float` literal (A3), its value carried
    /// as the `f64` **bit pattern** (`bits`, so [`ConstVal`] stays `Eq`) and
    /// the [`ScalarTy`] float tag it was pinned to. Codegen materializes it as a
    /// single `f64const` / `f32const`; the primitive-op tier, no floor leaf.
    Float {
        /// The literal's value, as its `f64` bit pattern (`f64::to_bits`).
        bits: u64,
        /// The pinned float tag (`F64` default; `F32` via turbofish).
        ty: ScalarTy,
    },
}

impl ConstVal {
    /// One default-width [`Self::Int`] word (`ScalarTy::Int` → `I64`) — the
    /// width-less constructor for the many pass/driver-synthesized `i64`
    /// immediates (variant tags, frame offsets, watermarks, loop bounds) that
    /// are genuinely `Int`. A **width-pinned literal** (`21::<u8>`) instead
    /// builds `Int { bits, ty }` directly with its checked width, so the
    /// `ScalarTy::Int` default lives in exactly one place.
    #[must_use]
    pub const fn int_word(bits: i64) -> Self {
        Self::Int {
            bits,
            ty: ScalarTy::Int,
        }
    }
}

/// The closed operator set of the primitive scalar tier — exactly the ops that
/// map 1:1 onto a single Cranelift instruction. One set over both classes: the
/// [`ScalarTy`](crate::layout::ScalarTy) tag on the
/// [`ScalarOp`](crate::floor_ir::ExprKind::ScalarOp) node decides int vs float
/// (`iadd`/`icmp` vs `fadd`/`fcmp`); the pass folds a typed-scalar HIR
/// `BinaryOp` into this by a type-directed fold. An operator outside the set (or
/// over non-scalar / untyped operands) stays the transitional
/// [`ExprKind::BinaryOp`](crate::floor_ir::ExprKind::BinaryOp).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ScalarBinOp {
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

impl ScalarBinOp {
    /// Whether this op is a comparison (`icmp`/`fcmp` → an `i8` Bool word)
    /// rather than arithmetic (`iadd`/`fadd`/… → a scalar word of the operand
    /// tag). The frame repr of a
    /// [`ExprKind::ScalarOp`](crate::floor_ir::ExprKind::ScalarOp) depends on it
    /// (`crate::layout`): an arithmetic op keeps its tag's repr, a comparison is
    /// the `Int` (Bool) word.
    #[must_use]
    pub const fn is_comparison(self) -> bool {
        matches!(
            self,
            Self::Eq | Self::Ne | Self::Lt | Self::Gt | Self::Le | Self::Ge
        )
    }
}
