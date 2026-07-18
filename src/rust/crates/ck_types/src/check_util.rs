//! Small free-function helpers shared by the body walker ([`crate::check`]) and
//! the diagnostic / predicate layers. Extracted so [`crate::check`] stays under
//! the architectural per-file line cap (R3) — none of these touch the `Walker`
//! state, so they read cleanly out of line.

use ck_resolve::LocalData;
use ck_span::Span;
use ck_syntax::FnDecl;

use crate::{Ty, assignable, display};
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
        Ty::Tuple(components) => {
            let new_components: Vec<Ty> = components.iter().map(soften_unbound).collect();
            Ty::tuple(new_components)
        }
        Ty::NamedTuple(components) => {
            let new_components: Vec<(ck_hir::Symbol, Ty)> = components
                .iter()
                .map(|(name, c)| (*name, soften_unbound(c)))
                .collect();
            Ty::named_tuple(new_components)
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

/// The interned name a v0 build recognizes as the assert-axis violation type —
/// the single tag [E0724](crate::diag::e0724) excludes from an `or`-surface.
/// Recognition is by name because v0 has no well-known-`TypeId` registry yet;
/// the name is effectively reserved by the global module/type uniqueness rule
/// (E0602), so a user cannot shadow it. Replace with a `TypeId` probe once the
/// stdlib pass interns the builtin types.
pub(crate) const ASSERT_VIOLATION: &str = "AssertViolation";

/// The interned name of the built-in `Error` trait — the inhabitant of the
/// closed [`Error` existential](crate::ExistentialKind::Error). The trap typing
/// reads `trap(e: Error)` as the existential by this name, and the existential's
/// field reads resolve against the trait of this name (`e.hint`). Recognition is
/// by name for the same reason as [`ASSERT_VIOLATION`]: v0 has no well-known-
/// `TypeId` registry yet, and the global type-uniqueness rule reserves the name.
pub(crate) const ERROR_NAME: &str = "Error";

/// Whether `ret` (a function's declared return type) names `AssertViolation` at
/// the top level — directly (`-> AssertViolation`) or as a member of its
/// `or`-surface (`-> T or AssertViolation`). Drives [E0724](crate::diag::e0724).
/// The check is top-level only: a user `data` whose *variant payload* embeds an
/// `AssertViolation` value is legal (errors are data — the exclusion fires on
/// the direct surface, not on transitively-carried payload types,
/// `docs/impl/type-system/TY8-or-surface-and-panic-payloads.md`).
pub(crate) fn surface_names_assert_violation(ret: &Ty, interner: &Interner) -> bool {
    let is_av = |ty: &Ty| matches!(ty, Ty::Nominal { id, .. } if interner.resolve(interner.type_data(*id).name) == ASSERT_VIOLATION);
    match ret {
        Ty::Union(members) => members.iter().any(is_av),
        single => is_av(single),
    }
}

/// The members of a union `from` that the consuming type `to` does **not**
/// admit — the "unhandled variants" of the [E0723](crate::diag::e0723)
/// caller-must-consume check. A member is *handled* when it is on its own
/// [`assignable`] into `to` (so `Int` is handled when returned against
/// `Int or TaskErr`, and `TaskErr` is the residual when narrowed to `Int`).
///
/// Returns an empty vec when `from` is not a union, or when every member is
/// admitted (the assignability already held — no E0723). The result drives
/// both the *decision* to fire E0723 (non-empty ⇒ fire) and the tag list the
/// message names.
pub(crate) fn union_unhandled(from: &Ty, to: &Ty) -> Vec<Ty> {
    let Ty::Union(members) = from else {
        return Vec::new();
    };
    members
        .iter()
        .filter(|m| !assignable(m, to))
        .cloned()
        .collect()
}

/// The synthesized result of a binary operator (LC1's minimal, synthesis-only
/// slice of operator typing): `+` over two `String`s is a `String` (the
/// transitional concat placeholder — `++` is the real concat operator of a
/// later slice, `plan_values_02.md` §4b), `+` over two same-type `Int`-family
/// operands is that operand type. Every other operator / operand shape is
/// `Ty::Unknown` (fail-soft): full operator typing is trait-dispatched TY4 work
/// (operators → declared traits), not synthesized here.
/// The operator symbol for a **value-logical** binary connective (`&&` / `||`,
/// B6a) — drives the `Bool` typing in [`Walker::synth_binary`] — else `None`.
pub(crate) const fn value_logical_symbol(op: ck_hir::BinOp) -> Option<&'static str> {
    match op {
        ck_hir::BinOp::AndAnd => Some("&&"),
        ck_hir::BinOp::OrOr => Some("||"),
        _ => None,
    }
}

pub(crate) fn add_result(
    op: ck_hir::BinOp,
    lhs: &Ty,
    rhs: &Ty,
    scope: &ck_hir::ModuleScope,
    interner: &mut ck_hir::Interner,
) -> Ty {
    if op != ck_hir::BinOp::Add {
        return Ty::Unknown;
    }
    match (lhs, rhs) {
        // `+` over two `String`/`EmptyString` operands is a `String` — the
        // TRANSITIONAL concat placeholder (`plan_values_02.md` §4b makes `++`
        // the real concat operator; until the operators slice lands it, `+`
        // carries string concat as it has since LC1). Recognized by the
        // well-known id (owned debt #3, owner: operators/literals slice), never
        // a name; the result is the bare `String` nominal (id-recognized
        // downstream — the concat desugar + arena sizing key on the id, not a
        // bound).
        (l, r)
            if crate::lift::is_string_or_empty_ty(l, interner)
                && crate::lift::is_string_or_empty_ty(r, interner) =>
        {
            crate::lift::default_string_nominal(scope, interner)
        }
        // `+` over two default-int-word leaves (the `{64, signed, int}` shape
        // — `Int`/`i64`, one type since the alias is transparent) is that
        // type. A shape test, never a name.
        (l, r) if l == r && crate::scalar::is_word_int_ty(l, interner) => l.clone(),
        _ => Ty::Unknown,
    }
}
