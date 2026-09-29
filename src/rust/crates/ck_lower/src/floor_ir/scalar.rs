//! The **scalar-tier vocabulary** of the Floor IR: the immediate constant
//! ([`ConstVal`]) and the one primitive-operator set ([`ScalarBinOp`]) the pass
//! allocates for its own synthesized scalar compares/arithmetic (loop
//! counters, watermark/tag increments — see `lower.rs`'s module docs for how
//! user-level operators reach a Cranelift op today, through `Call` + the
//! codegen intrinsic-target table, not this node). Split out of
//! `floor_ir.rs` so the module stays under the R3 per-crate file-LoC cap.
//!
//! The operator set is the **primitive-op tier** — each variant maps 1:1 onto a
//! single Cranelift instruction (`iadd`/`fadd`/…), NOT a floor intrinsic — so
//! the floor ISA row-set does not grow. It is a **single** set over both the
//! integer and float classes: the [`LeafRepr`] tag on
//! the [`ScalarOp`](crate::floor_ir::ExprKind::ScalarOp) node selects the class
//! (float → `fadd`/…/`fcmp`; int → `iadd`/…/`icmp`), so codegen is a mechanical
//! translator with one write-once dispatch — never a per-family node or fn.

use ck_hir::LeafRepr;

/// An immediate scalar constant — the value is **on the node** (folded from
/// source by the pass), never re-read from a span downstream.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ConstVal {
    /// One integer word carrying its **manifest width** (B2) — a parsed integer
    /// literal pinned to its checked leaf's repr (`21::<u8>` → `{8, unsigned}`;
    /// a bare `21` → the default int word), or a pass/driver-synthesized `Int`
    /// word (a variant tag, a frame offset, a watermark) via
    /// [`Self::int_word`]. The repr **is** the value's Cranelift type: codegen
    /// emits `iconst` at the repr's machine width (the generic `(float, size)`
    /// law), so a narrow int is a genuine `I8`/`I16`/`I32` — no i64 flatten.
    /// Mirrors [`Self::Float`], whose `ty` already carries its width.
    Int {
        /// The literal's value, as an `i64` (the low bits are the value for a
        /// narrow repr; codegen's `iconst` masks to the repr's width).
        bits: i64,
        /// The pinned leaf repr (the default int word when unpinned).
        ty: LeafRepr,
    },
    /// One `i8` word (`0` / `1`) — a `Bool` pattern constant (`true` / `false`
    /// arms compare against the scrutinee's `i8` comparison result).
    Bool(bool),
    /// A `String` literal's decoded (escape-processed) text. Codegen defines it
    /// as read-only data and materializes the `(ptr, len)` pair.
    Str(Box<str>),
    /// One IEEE float word — a parsed `Float` literal (A3), its value carried
    /// as the `f64` **bit pattern** (`bits`, so [`ConstVal`] stays `Eq`) and
    /// the float leaf repr it was pinned to. Codegen materializes it as a
    /// single `f64const` / `f32const`; the primitive-op tier, no floor leaf.
    Float {
        /// The literal's value, as its `f64` bit pattern (`f64::to_bits`).
        bits: u64,
        /// The pinned float leaf repr (`f64`'s when unpinned).
        ty: LeafRepr,
    },
}

impl ConstVal {
    /// One default-width [`Self::Int`] word ([`LeafRepr::word_int`] → `I64`) —
    /// the width-less constructor for the many pass/driver-synthesized `i64`
    /// immediates (variant tags, frame offsets, watermarks, loop bounds) that
    /// are genuinely the default int. A **width-pinned literal** (`21::<u8>`)
    /// instead builds `Int { bits, ty }` directly with its checked repr, so
    /// the default lives in exactly one place.
    #[must_use]
    pub const fn int_word(bits: i64) -> Self {
        Self::Int {
            bits,
            ty: LeafRepr::word_int(),
        }
    }
}

/// The closed operator set of the primitive scalar tier — the ops that map 1:1
/// onto a single Cranelift instruction, and [`Self::Refuses`], the integer
/// guard's test (one overflow flag or compare; `MIN / -1` is two compares and a
/// `band`). One set over both classes: the
/// [`LeafRepr`] tag on the
/// [`ScalarOp`](crate::floor_ir::ExprKind::ScalarOp) node decides int vs float
/// (`iadd`/`icmp` vs `fadd`/`fcmp`). This set is what the pass reaches for
/// when IT synthesizes a scalar compare/arithmetic node directly (a loop
/// counter, a watermark or variant-tag increment); user source-level
/// operators reach the same Cranelift ops via `MethodCall` → `Call` →
/// codegen's intrinsic-target fold, never via a direct construction of this
/// node (see `lower.rs`'s module docs).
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
    /// Whether the integer operation `a op b` meets the refusal at the node's
    /// repr: the run-time half of the exact fold ([`ck_hir::fold_int`]), a
    /// truth word the integer guard branches on. `+ - *` read the machine's
    /// overflow flag (`sadd_overflow`, `umul_overflow`, …), a signed division
    /// `MIN / -1`, a shift an amount outside `0..size`, a division a zero
    /// divisor. The pair is one of [`ck_hir::IntOp::refusals`].
    Refuses(ck_hir::IntOp, ck_hir::IntRefusal),
}

impl ScalarBinOp {
    /// Whether this op yields a truth word (`icmp`/`fcmp`, or a refusal test →
    /// an `i8` Bool word) rather than arithmetic (`iadd`/`fadd`/… → a scalar
    /// word of the operand tag). The frame repr of a
    /// [`ExprKind::ScalarOp`](crate::floor_ir::ExprKind::ScalarOp) depends on it
    /// (`crate::layout`): an arithmetic op keeps its tag's repr, a comparison is
    /// the `Int` (Bool) word.
    #[must_use]
    pub const fn is_comparison(self) -> bool {
        matches!(
            self,
            Self::Eq | Self::Ne | Self::Lt | Self::Gt | Self::Le | Self::Ge | Self::Refuses(..)
        )
    }
}
