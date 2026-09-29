//! The driver-settled **module-const fact table** (the `VariantFacts`
//! pattern): each foldable `const`'s [`ConstId`] → its compile-time
//! [`ConstVal`].
//!
//! Law 1: a module `const` is a number the compiler computes from source, so
//! a reference to one lowers to exactly the immediate its literal would — no
//! storage, no load, zero footprint. The driver folds every initializer it
//! can (literals, references to other consts, parenthesized integer
//! arithmetic) before lowering begins (`ck_driver::compile::const_fold`); a
//! reference to a const absent from this table is the honest spanned
//! [`super::LowerError::ConstUnfoldable`], never a guess.

use std::collections::HashMap;

use ck_hir::{ConstId, Symbol};
use ck_span::Span;

use crate::floor_ir::{ConstVal, ExprId, ExprKind};

use super::{LowerError, Lowering, literals};
use ck_hir::ExprId as HirExprId;

/// The settled `ConstId → ConstVal` table. Absence means "the driver could
/// not fold this initializer" — the lowering refuses the reference with a
/// spanned error; it never invents a value.
#[derive(Clone, Debug, Default)]
pub struct ConstFacts {
    map: HashMap<ConstId, ConstVal>,
    /// The folded fields of const RECORDS, `(const, field)` → value: a field
    /// of a const record whose initializer folds lowers to its immediate.
    fields: HashMap<(ConstId, Symbol), ConstVal>,
}

impl ConstFacts {
    /// Record one folded const.
    pub fn insert(&mut self, id: ConstId, value: ConstVal) {
        self.map.insert(id, value);
    }

    /// The folded value of `id`, if its initializer folded.
    #[must_use]
    pub fn get(&self, id: ConstId) -> Option<&ConstVal> {
        self.map.get(&id)
    }

    /// Record one folded field of a const record.
    pub fn insert_field(&mut self, id: ConstId, field: Symbol, value: ConstVal) {
        self.fields.insert((id, field), value);
    }

    /// The folded value of `id.field`, if that field's initializer folded.
    #[must_use]
    pub fn get_field(&self, id: ConstId, field: Symbol) -> Option<&ConstVal> {
        self.fields.get(&(id, field))
    }
}

// The fold's lowering arm and the exported literal readers live here with
// the table (split from `lower.rs` for the R3 file cap).

/// Parse an `Int` literal's source text by the ONE integer reader (LC2's
/// fold-once discipline) — exported for the driver's const fold, so a
/// `const` initializer's literal parses by exactly the law a body literal
/// does.
///
/// # Errors
/// [`LowerError::IntLiteral`] when the span's text is not a base-10 integer.
pub fn read_int_literal(src: &str, span: Span) -> Result<i64, LowerError> {
    literals::read_int(src, span)
}

/// The `Bool` twin of [`read_int_literal`] — the one boolean reader,
/// returning the `0`/`1` word.
///
/// # Errors
/// [`LowerError::BoolLiteral`] when the text is neither `true` nor `false`.
pub fn read_bool_literal(src: &str, span: Span) -> Result<i64, LowerError> {
    literals::read_bool(src, span)
}

impl Lowering<'_> {
    /// Lower a read of a type's value parameter (`xs.size`,
    /// `docs/05-control.md` ruling 3) to the immediate the checker settled:
    /// the number is a fact of the receiver's TYPE, so the receiver is never
    /// evaluated and no word of it is read.
    ///
    /// A read off a bound-free parameter, or off a type whose bound a signature
    /// reads off a parameter, that no stamp settled has no number.
    /// It stays a spanned `Unsupported` node, the pass's honest placeholder:
    /// codegen refuses it, and a size walk sees an immediate that allocates
    /// nothing, which is what every stamp of it is. The emit paths never hand
    /// codegen such a body: a template reached unstamped is refused first
    /// (`MonoError::NoInstantiation`).
    pub(super) fn lower_bound_read(&mut self, hid: HirExprId, read: ck_types::BoundRead) -> ExprId {
        let span = self.hir.expr(hid).span;
        let kind = match read {
            ck_types::BoundRead::Folded(value) => match i64::try_from(value) {
                Ok(bits) => ExprKind::Const(ConstVal::Int {
                    bits,
                    ty: self
                        .leaf_ty_of(hid)
                        .unwrap_or_else(ck_hir::LeafRepr::word_int),
                }),
                Err(_) => ExprKind::Unsupported,
            },
            ck_types::BoundRead::Param { .. }
            | ck_types::BoundRead::Sig(_)
            | ck_types::BoundRead::Binder(_) => ExprKind::Unsupported,
        };
        let id = self.builder.alloc(kind, span);
        self.record_type(id, hid);
        id
    }

    /// Lower a reference to a module `const` (T4): the driver-folded
    /// [`ConstVal`] becomes the same immediate node its literal would be,
    /// riding the ONE `coerce` entry exactly as [`Self::lower_lit`]'s `Int`
    /// arm does (so `X::u8` narrows by the same law as `42::u8`). A const the
    /// driver could not fold is the honest spanned
    /// [`LowerError::ConstUnfoldable`] — never a guessed value.
    pub(super) fn lower_const_ref(
        &mut self,
        hid: HirExprId,
        cid: ck_hir::ConstId,
        span: Span,
    ) -> Result<ExprId, LowerError> {
        let Some(val) = self.const_facts.get(cid).cloned() else {
            return Err(LowerError::ConstUnfoldable(span));
        };
        self.lower_const_val(hid, &val, span)
    }

    /// The immediate a folded const value lowers to, coerced to the site's
    /// type — shared by a const reference and a const record's field read.
    pub(super) fn lower_const_val(
        &mut self,
        hid: HirExprId,
        val: &ConstVal,
        span: Span,
    ) -> Result<ExprId, LowerError> {
        let (kind, intrinsic) = match val {
            ConstVal::Int { bits, ty } => (
                ExprKind::Const(ConstVal::Int {
                    bits: *bits,
                    ty: *ty,
                }),
                Some(*ty),
            ),
            other => (ExprKind::Const(other.clone()), None),
        };
        let id = self.builder.alloc(kind, span);
        self.record_type(id, hid);
        match intrinsic {
            Some(from) => {
                let to = self.types.types.get(&hid).cloned();
                self.coerce(id, Some(from), to, span)
            }
            None => Ok(id),
        }
    }
}
