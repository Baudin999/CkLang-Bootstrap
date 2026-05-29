//! Small free-function helpers shared by the body walker ([`crate::check`]) and
//! the diagnostic / predicate layers. Extracted so [`crate::check`] stays under
//! the architectural per-file line cap (R3) — none of these touch the `Walker`
//! state, so they read cleanly out of line.

use ck_resolve::LocalData;
use ck_span::Span;
use ck_syntax::FnDecl;

use crate::{Ty, display};
use ck_hir::{Interner, LocalId};

/// The name-token span of a function declaration — used as the secondary span
/// for E0703 when the declaration omits an explicit `-> Ret` arrow.
pub(crate) fn fn_decl_name_span(fn_decl: FnDecl<'_>) -> Span {
    fn_decl.name().map_or_else(
        || {
            fn_decl.body().map_or(
                Span::new(ck_span::FileId(0), ck_span::BytePos(0), ck_span::BytePos(0)),
                |b| b.span,
            )
        },
        |n| n.span,
    )
}

/// A residual `Var` in the post-substitution parameter type is replaced by
/// `Unknown` so the `assignable` short-circuit suppresses the E0702 cascade
/// — the E0706 already named the slot that could not be pinned. Composites
/// are walked, so a `List<?A>` against `List<Int>` softens to `List<Unknown>`
/// (which collapses to `Unknown` per the absorbing rule) rather than firing
/// a misleading "expected `?` found `Int`" diagnostic.
pub(crate) fn soften_unbound(ty: &Ty) -> Ty {
    match ty {
        Ty::Var(_) => Ty::Unknown,
        Ty::Nominal { id, args } => {
            let new_args: Vec<Ty> = args.iter().map(soften_unbound).collect();
            Ty::nominal(*id, new_args)
        }
        Ty::Fn { params, ret } => {
            let new_params: Vec<Ty> = params.iter().map(soften_unbound).collect();
            Ty::func(new_params, soften_unbound(ret))
        }
        Ty::Union(members) => {
            let new_members: Vec<Ty> = members.iter().map(soften_unbound).collect();
            Ty::union(new_members)
        }
        other => other.clone(),
    }
}

/// Find the [`LocalId`] whose name-span equals `span`. Mirrors the lookup the
/// lowering pass uses for `let` binders.
pub(crate) fn local_for_span(locals: &[LocalData], span: Span) -> Option<LocalId> {
    locals
        .iter()
        .position(|l| l.span == span)
        .map(|i| LocalId(u32::try_from(i).expect("ck_types: LocalId fits in u32")))
}

/// Render a [`Ty`] in display form for the diagnostics module's templated
/// messages.
pub(crate) fn render_ty(ty: &Ty, interner: &Interner) -> String {
    format!("{}", display(ty, interner))
}
