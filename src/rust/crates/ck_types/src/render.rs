//! Rendering a [`Ty`] in user-facing display form — the diagnostic templates'
//! type-naming surface, split out of `lib.rs` for the R3 file-LoC cap.

use ck_hir::{Interner, Symbol};
use std::fmt;

use crate::{ActorTarget, ConstExpr, ConstValue, ExistentialKind, Ty};

/// Render `ty` as the user-facing string the diagnostic templates name it by
/// (the "named in display form" phrase in the TY2 spec). The interner resolves
/// nominal [`TypeId`]s back to their declared text; primitives use their
/// keyword spelling, unions render as `A or B`, function types as
/// `Fn(A) -> B`, the bottom / one-value / fail-soft sentinels as `Nothing` /
/// `Unit` / `_`.
///
/// `Display` is on the wrapper rather than directly on [`Ty`] because nominal
/// rendering needs the interner; carrying it through the wrapper keeps `Ty`'s
/// own surface free of the dependency. Idiom: `format!("{}", display(&ty, &i))`.
#[must_use]
pub fn display<'a>(ty: &'a Ty, interner: &'a Interner) -> TyDisplay<'a> {
    TyDisplay { ty, interner }
}

/// The [`Display`](fmt::Display) carrier for a [`Ty`], paired with the interner
/// that resolves its nominal handles back to source text. Construct one via
/// [`display`].
#[derive(Clone, Copy)]
pub struct TyDisplay<'a> {
    ty: &'a Ty,
    interner: &'a Interner,
}

impl fmt::Display for TyDisplay<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_ty(self.ty, self.interner, f)
    }
}

/// Render a symbolic value expression ([`ConstExpr`]) in a readable form for a
/// generic-impl-head diagnostic: a literal, a parameter name, or a `method(a,
/// b)` application. Never on a resolved-type render path (those carry `Int`).
fn write_const_expr(
    expr: &ConstExpr,
    interner: &Interner,
    f: &mut fmt::Formatter<'_>,
) -> fmt::Result {
    match expr {
        ConstExpr::Lit(n) => write!(f, "{n}"),
        ConstExpr::Param(sym) => f.write_str(interner.resolve(*sym)),
        ConstExpr::Call { method, args } => {
            f.write_str(interner.resolve(*method))?;
            f.write_str("(")?;
            for (i, arg) in args.iter().enumerate() {
                if i > 0 {
                    f.write_str(", ")?;
                }
                write_const_expr(arg, interner, f)?;
            }
            f.write_str(")")
        }
    }
}

/// Render one value argument by its form: a literal (`12`), a concrete tag as
/// its variant's name (`Money<USD>` shows `Currency::USD`), or a symbolic size
/// expression as its tree (`String<sa + sb>` — user-facing only in an impl-head
/// diagnostic; every resolved type carries the `Int` form).
fn write_const_value(
    value: &ConstValue,
    interner: &Interner,
    f: &mut fmt::Formatter<'_>,
) -> fmt::Result {
    match value {
        ConstValue::Int(n) => write!(f, "{n}"),
        ConstValue::Tag(tid) => f.write_str(interner.resolve(interner.type_data(*tid).name)),
        ConstValue::Sym(expr) => write_const_expr(expr, interner, f),
    }
}

fn write_ty(ty: &Ty, interner: &Interner, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match ty {
        // A scalar leaf, `String<N>`, `EmptyString`, and every user nominal all
        // render by their declared name (`i64`, `Bool`, `String<8>`) — the one
        // `Nominal` arm below; there is no per-type render carve-out.
        Ty::Nominal { id, args } => {
            f.write_str(interner.resolve(interner.type_data(*id).name))?;
            if !args.is_empty() {
                f.write_str("<")?;
                for (i, arg) in args.iter().enumerate() {
                    if i > 0 {
                        f.write_str(", ")?;
                    }
                    write_ty(arg, interner, f)?;
                }
                f.write_str(">")?;
            }
            Ok(())
        }
        // Union members are normalized into a canonical order, so the rendered
        // form is the same for every spelling of one union.
        Ty::Union(members) => {
            for (i, m) in members.iter().enumerate() {
                if i > 0 {
                    f.write_str(" or ")?;
                }
                write_ty(m, interner, f)?;
            }
            Ok(())
        }
        Ty::Var(v) => write!(f, "?{}", v.0),
        // A value argument renders by its form (`List<Int, 12>` → `12`,
        // `Money<USD>` → the tag's variant name, `String<sa + sb>` → its tree).
        Ty::Value { value, .. } => write_const_value(value, interner, f),
        Ty::Fn { params, ret } => {
            f.write_str("Fn(")?;
            for (i, p) in params.iter().enumerate() {
                if i > 0 {
                    f.write_str(", ")?;
                }
                write_ty(p, interner, f)?;
            }
            f.write_str(") -> ")?;
            write_ty(ret, interner, f)
        }
        // Both tuple spellings render in their source `(| … |)` form; the named
        // one carries its labels (part of its identity), the positional one does
        // not. Extracted so `write_ty` stays under the R4 function cap.
        Ty::Tuple(components) => write_tuple(components.iter().map(|c| (None, c)), interner, f),
        Ty::NamedTuple(components) => {
            write_tuple(components.iter().map(|(n, c)| (Some(*n), c)), interner, f)
        }
        Ty::Nothing => f.write_str("Nothing"),
        Ty::Unit => f.write_str("Unit"),
        // The only existential renders by its source name (`trap(e: _)`).
        Ty::Existential(ExistentialKind::Error) => f.write_str("Error"),
        // An actor reference renders in the documented `Actor<T>` form
        // (docs/actors.md · "Actor IDs and references"); the ambient `sender`
        // is the opaque `Actor<_>`.
        Ty::Actor(ActorTarget::Declared(id)) => {
            write!(
                f,
                "Actor<{}>",
                interner.resolve(interner.actor_data(*id).name)
            )
        }
        Ty::Actor(ActorTarget::Opaque) => f.write_str("Actor<_>"),
        Ty::Unknown => f.write_str("_"),
    }
}

/// Render a tuple's `(| … |)` body from its components, each an optional label
/// paired with its type. A `Some(label)` component prints `name: T` (the named
/// tuple, `Ty::NamedTuple`); a `None` component prints just `T` (the positional
/// `Ty::Tuple`). Shared by both tuple arms of [`write_ty`].
fn write_tuple<'a>(
    components: impl Iterator<Item = (Option<Symbol>, &'a Ty)>,
    interner: &Interner,
    f: &mut fmt::Formatter<'_>,
) -> fmt::Result {
    f.write_str("(| ")?;
    for (i, (label, c)) in components.enumerate() {
        if i > 0 {
            f.write_str(", ")?;
        }
        if let Some(name) = label {
            write!(f, "{}: ", interner.resolve(name))?;
        }
        write_ty(c, interner, f)?;
    }
    f.write_str(" |)")
}
