//! Rendering a [`Ty`] in user-facing display form — the diagnostic templates'
//! type-naming surface, split out of `lib.rs` for the R3 file-LoC cap.

use ck_hir::Interner;
use std::fmt;

use crate::{ActorTarget, ConstValue, ExistentialKind, Ty};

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

fn write_ty(ty: &Ty, interner: &Interner, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match ty {
        // A scalar leaf is an ordinary nominal — it renders by its declared
        // name (`i64`, `Bool`), the `Nominal` arm below.
        Ty::String => f.write_str("String"),
        Ty::EmptyString => f.write_str("EmptyString"),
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
        // A value argument renders as its literal (`List<Int, 12>` shows `12`).
        Ty::Value {
            value: ConstValue::Int(n),
            ..
        } => write!(f, "{n}"),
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
        // A structural tuple renders in its source `(| T, U |)` form. Labels are
        // not carried in the type, so the rendered form is positional.
        Ty::Tuple(components) => {
            f.write_str("(| ")?;
            for (i, c) in components.iter().enumerate() {
                if i > 0 {
                    f.write_str(", ")?;
                }
                write_ty(c, interner, f)?;
            }
            f.write_str(" |)")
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
