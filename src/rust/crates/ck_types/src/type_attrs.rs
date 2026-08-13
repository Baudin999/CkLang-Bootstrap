//! The **type-attribute record** — `plan_sizes.md` §1.3 (decisions E, F).
//!
//! The whole amendment is one line:
//!
//! > **A type name in value position denotes its attribute record.**
//!
//! `bits` / `signed` / `float` / `size` are that record's fields, so `u64.size`
//! is ordinary field access on an ordinary record and `.` keeps its exact
//! `docs/syntax.md` definition ("member access on a **value** — reads a
//! member's value"). No new operator, no new keyword, no per-type arm.
//!
//! **The field set falls out of the declaration, never out of a name.** A
//! declaration that carries a machine-attribute block (`Floor.ckh`'s
//! `newtype u64 { size: 64, signed: false, float: false }`, interned as a
//! [`LeafRepr`]) exposes the three attributes it declared; every declaration
//! exposes the one attribute that is *derived* for all of them — `size`
//! (decision G: "every type has `.size`, and `sizeof::<T>() == T.size`,
//! universally"). So `Person.bits` is refused for the same reason
//! `Person.nonsense` is — a record declares no such member, **E0718** — and
//! that refusal needs no leaf-only special case to state it.
//!
//! **Units** (`plan_sizes.md` §1.2, RULED owner 2026-08-13 · questions.md #10):
//! `bits` is the declared machine width; `size` is always **bytes**, derived.
//!
//! Both halves of the law live in this one file so they cannot drift: the type
//! stage's field lookup ([`read_type_attr`]) and the const-fold that gives the
//! same access its value ([`fold_type_attr`]). The fold reads the EXISTING
//! record-layout law ([`crate::type_size`]) for `.size` — there is exactly one
//! size computation in the compiler, and `plan_sizes.md` Stage 3 repoints
//! *that* one at CkLang source.

use ck_hir::{Interner, Symbol, TypeId};

use crate::{Ty, TypeLayout, UnboundedComponent, type_size};

/// The one reserved spelling of each attribute — a language-level member name
/// applied generically to *every* type, the same shape as
/// `field_access::REP_ACCESSOR`'s `value`, and emphatically not a per-type name
/// probe (a `resolve(id) == "u64"` is what `CLAUDE.md` §2 forbids).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TypeAttr {
    /// `.size` — the derived byte footprint. **Universal** (decision G).
    Size,
    /// `.bits` — the declared machine width. Only where a machine-attribute
    /// block was declared.
    Bits,
    /// `.signed` — the declared signed/unsigned split. Declared-only.
    Signed,
    /// `.float` — the declared int-vs-float family. Declared-only.
    Float,
}

impl TypeAttr {
    /// The attribute `name` spells, or `None` if it spells no attribute.
    fn from_name(name: &str) -> Option<Self> {
        match name {
            "size" => Some(Self::Size),
            "bits" => Some(Self::Bits),
            "signed" => Some(Self::Signed),
            "float" => Some(Self::Float),
            _ => None,
        }
    }

    /// The attribute's type. A width answers in the machine word — the type
    /// `Prelude::sizeof` returns, so `sizeof::<T>() == T.size` typechecks at
    /// the base (`plan_sizes.md` §1.1). A declared flag answers in `Bool`.
    fn ty(self, interner: &Interner) -> Ty {
        match self {
            Self::Size | Self::Bits => crate::scalar::word_ty(interner),
            Self::Signed | Self::Float => crate::scalar::bool_ty(interner),
        }
    }
}

/// Read `field` off the attribute record of the type `id` denotes — the type
/// stage's half of the §1.3 law. `Some((attr, ty))` when the type's
/// declaration exposes that attribute; `None` when it does not, which the
/// caller reports as the ordinary unknown-field **E0718**.
///
/// A `Ty::Nominal` is the only receiver shape that has an attribute record: a
/// type name in value position. The field set is a function of the
/// declaration — [`Interner::leaf_repr`] is *present* exactly when the
/// declaration carries a machine-attribute block — never of the type's name.
#[must_use]
pub fn read_type_attr(id: TypeId, field: Symbol, interner: &Interner) -> Option<(TypeAttr, Ty)> {
    let attr = TypeAttr::from_name(interner.resolve(field))?;
    if attr != TypeAttr::Size && interner.leaf_repr(id).is_none() {
        return None;
    }
    Some((attr, attr.ty(interner)))
}

/// The [`Ty`] a **bare type name** denotes — `crate::lift`'s no-turbofish case,
/// re-entered from a [`TypeId`] by a reader that holds no CST: pin the arity
/// defaults (bare `String` IS `String<64>`, the `Types.ck` locked rule), then
/// expand a `data` head to its variant union.
///
/// Every reader of [`fold_type_attr`] must lift through here. `sizeof::<T>()`
/// reaches the size fold through the CST lift, so a `T.size` that lifted `T`
/// differently would make decision G's `sizeof::<T>() == T.size` false for
/// exactly the shapes the two lifts disagree on — which is how a `data` head
/// (opaque as a bare nominal, sizeable as a union) was caught diverging while
/// this surface was being built.
#[must_use]
pub fn bare_nominal_ty(id: TypeId, scope: &ck_hir::ModuleScope, interner: &mut Interner) -> Ty {
    let args = crate::lift::arity_default_args(id, scope, interner);
    crate::lift::data_or_nominal(id, args, interner)
}

/// The folded value of `attr` on the type `id` denotes — the const-eval half of
/// the §1.3 law, and the ONE place a `T.<attr>` access acquires a number.
/// `ty` is `id` lifted through [`bare_nominal_ty`].
///
/// `.size` is the byte footprint through the existing record-layout law
/// ([`type_size`], the `plan_sizes.md` §2 IST seam) — the SAME fold
/// `sizeof::<T>()` runs, over the SAME lifted `Ty`, which is what makes
/// decision G's `sizeof::<T>() == T.size` an identity rather than a
/// coincidence. The declared attributes come straight off the interned block,
/// which only a single nominal has: `.bits` is its width, `.signed` / `.float`
/// its flags as truth words (`1` / `0`).
///
/// # Errors
/// [`AttrFoldError::Unbounded`] when `.size` is asked of a type with no static
/// bound — the components that lack one, for the diagnostic;
/// [`AttrFoldError::NotDeclared`] when a declared-only attribute is asked of a
/// type whose declaration carries no machine-attribute block (a shape the type
/// stage already refused as E0718; the fold restates it rather than guessing).
pub fn fold_type_attr(
    attr: TypeAttr,
    (id, ty): (TypeId, &Ty),
    interner: &Interner,
    layout: &impl TypeLayout,
) -> Result<i64, AttrFoldError> {
    if attr == TypeAttr::Size {
        let size = type_size(ty, layout);
        if !size.unbounded.is_empty() {
            return Err(AttrFoldError::Unbounded(size.unbounded));
        }
        return Ok(i64::try_from(size.bounded_bytes).unwrap_or(i64::MAX));
    }
    let repr = interner.leaf_repr(id).ok_or(AttrFoldError::NotDeclared)?;
    Ok(match attr {
        TypeAttr::Bits => i64::try_from(repr.size).unwrap_or(i64::MAX),
        TypeAttr::Signed => i64::from(repr.signed),
        TypeAttr::Float => i64::from(repr.float),
        TypeAttr::Size => unreachable!("the Size arm returned above"),
    })
}

/// Why a `T.<attr>` access could not be folded to a number.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum AttrFoldError {
    /// `.size` of a type with no static bound, and the components that lack
    /// one. Reported as a refusal — a size query with no answer is an error,
    /// never a guess (`CLAUDE.md` §1 rule 1).
    Unbounded(Vec<UnboundedComponent>),
    /// A declared-only attribute (`.bits` / `.signed` / `.float`) on a type
    /// whose declaration carries no machine-attribute block.
    NotDeclared,
}
