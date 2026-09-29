//! **What a declaration binds** — the single answer to "which names are in
//! scope as generic parameters here?", read by the signature lift and by
//! [`crate::param_args`]'s E0742 walk so the two can never disagree about
//! whether a name is free.
//!
//! There are exactly two binding forms, and neither is keyed on the declaration
//! that carries it:
//!
//! 1. a **`<…>` binder list** — one production (`ck_parser::parse_generic_params`)
//!    used at every one of the nine declaration sites (`fn`, `trait` ×2,
//!    `newtype` / `type`, `effect` ×2, `record`, `actor`). A bare binder (`T`)
//!    binds a type; an annotated one (`n: Size`) binds a value. The annotation
//!    fixes the kind — there is no arm for `fn` and no arm for `newtype`;
//! 2. an **`impl` head** — `impl Collection<List<Int, n>, Int>` binds `n` by
//!    appearance in a value slot, which is what makes one impl block serve every
//!    bound (const-parameterised impl generics, OQ#25). Which slots are value
//!    slots comes from the head type's own [`ck_hir::GenericParamDecl`]s, never
//!    from the identifier's case.
//!
//! A binder scope NESTS: an impl head's binders are visible in every method
//! signature inside it, so the two lists concatenate outermost-first. Without
//! that, a head binder looks free in the very signatures it was written for.

use ck_hir::{GenericParamDecl, Interner, ModuleScope, ParamKind, Symbol};
use ck_span::Span;
use ck_syntax::{SyntaxChild, SyntaxKind, SyntaxNode};

use super::{
    GenericParam, GenericParamMap, first_node_of_kind, resolve_head_type_id, type_path_segments,
    value_slot_const, value_slot_tag,
};
use crate::TypeVarId;

/// Every generic-parameter binder the declaration `node` introduces, in source
/// order. Type binders draw successive [`TypeVarId`]s from `next_var`.
///
/// Nothing here asks what kind of declaration `node` is except for the one
/// question that genuinely differs — whether it is an `impl`, whose head is a
/// binding site rather than a use site. Every other declaration is read through
/// its `<…>` list, and a declaration that carries none binds nothing.
pub(crate) fn decl_binders(
    node: &SyntaxNode,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
    next_var: &mut u32,
) -> Vec<GenericParam> {
    let mut out = binder_list(ck_syntax::generic_params(node), src, interner, next_var);
    if node.kind == SyntaxKind::ImplDecl
        && let Some(args) = first_node_of_kind(node, SyntaxKind::GenericArgs)
    {
        collect_head_binders(args, src, scope, interner, &mut out);
    }
    out
}

/// A `<…>` binder list, lifted to [`GenericParam`]s. The **one** reading of a
/// binder list, taken by every declaration that has one — the list arrives as
/// [`ck_syntax::TypeParam`]s, which is the same projection `fn`, `trait`,
/// `record`, `newtype`, `data`, `actor` and `effect` all produce.
///
/// # Panics
///
/// If the [`TypeVarId`] space is exhausted (more than `u32::MAX` type binders in
/// one build) — the same guard the signature pass has always carried.
pub fn binder_list(
    params: Vec<ck_syntax::TypeParam<'_>>,
    src: &str,
    interner: &mut Interner,
    next_var: &mut u32,
) -> Vec<GenericParam> {
    let mut out = Vec::new();
    for param in params {
        let tok = param.name();
        let name = interner.intern(tok.text(src));
        // The annotation is what fixes the kind, at every binding site alike.
        if let Some(head) = param.annotation_head() {
            let ty = interner.intern(head.text(src));
            out.push(GenericParam::value(name, ty, tok.span));
        } else {
            let var = TypeVarId(*next_var);
            *next_var = next_var
                .checked_add(1)
                .expect("ck_types: TypeVarId space exhausted (> u32::MAX)");
            out.push(GenericParam::ty(name, var, tok.span));
        }
    }
    out
}

/// Collect the **value binders an `impl` head introduces by appearance** into
/// `out`, walking its type-argument list. A slot the head type declares as a
/// value slot and that is filled by a name the compiler has no number for is a
/// binder; a slot filled by a concrete tag or a settled `const` is a value being
/// SUPPLIED, not a name being bound, so it is skipped. Type slots recurse, which
/// is how the `n` inside `impl Collection<List<Int, n>, Int>` is reached at all.
fn collect_head_binders(
    args_node: &SyntaxNode,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
    out: &mut Vec<GenericParam>,
) {
    for child in &args_node.children {
        if let SyntaxChild::Node(n) = child {
            collect_binders_in_type_expr(n.as_ref(), src, scope, interner, out);
        }
    }
}

/// One `Head<…>` argument of an impl head: pair its slots against `Head`'s
/// declared parameters (the same positional slotting the lift and the E0742 walk
/// apply) and bind the names in its value slots.
fn collect_binders_in_type_expr(
    node: &SyntaxNode,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
    out: &mut Vec<GenericParam>,
) {
    let (Some(args_node), Some(path)) = (
        first_node_of_kind(node, SyntaxKind::GenericArgs),
        first_node_of_kind(node, SyntaxKind::TypePath),
    ) else {
        return;
    };
    let segments = type_path_segments(path, src);
    let [head] = segments.as_slice() else {
        return;
    };
    let Some(id) = resolve_head_type_id(head, scope, interner) else {
        return;
    };
    let params: Vec<GenericParamDecl> = interner.generic_params(id).to_vec();
    let mut slot = 0usize;
    for child in &args_node.children {
        match child {
            SyntaxChild::Node(n) => {
                match params.get(slot) {
                    Some(
                        decl @ GenericParamDecl {
                            kind: ParamKind::Value { ty },
                            ..
                        },
                    ) => bind_value_slot(n.as_ref(), decl, *ty, src, scope, interner, out),
                    _ => collect_binders_in_type_expr(n.as_ref(), src, scope, interner, out),
                }
                slot += 1;
            }
            SyntaxChild::Token(t)
                if matches!(
                    t.kind,
                    SyntaxKind::IntLit | SyntaxKind::StringLit | SyntaxKind::Underscore
                ) =>
            {
                slot += 1;
            }
            SyntaxChild::Token(_) => {}
        }
    }
}

/// Bind every name one value slot of an impl head spells, unless the slot is
/// already a value the compiler HAS — a concrete tag (`Money<USD>`) or a `const`
/// the fold settled (`String<CAP>`). Those two are supplied numbers, and reading
/// them as binders would put a name in scope that names itself.
#[allow(clippy::too_many_arguments)] // the slot bind threads the arg node, its declared param and that param's declared-type symbol, plus source/scope/interner and the binder sink.
fn bind_value_slot(
    node: &SyntaxNode,
    decl: &GenericParamDecl,
    ty: Symbol,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
    out: &mut Vec<GenericParam>,
) {
    if value_slot_tag(node, Some(decl), src, scope, interner).is_some()
        || value_slot_const(node, Some(decl), src, scope, interner).is_some()
    {
        return;
    }
    let Some(names) = value_slot_names(node, src) else {
        return;
    };
    for (text, span) in names {
        let name = interner.intern(text);
        out.push(GenericParam::value(name, ty, span));
    }
}

/// Every NAME a value-slot argument spells, with its span — `n` for `List<Int,
/// n>`, `[sa, sb]` for `String<sa + sb>`, the empty list for `String<64 * 2>`.
/// `None` when the node is not a value-slot spelling at all (a `Head<…>` type
/// application, a union, a tuple), which is the shape that can never be a size.
///
/// The one reading shared by the binding side (which turns these into binders)
/// and the checking side (which asks whether each is bound) — so a spelling the
/// head binds is exactly a spelling a method signature may use.
pub(crate) fn value_slot_names<'a>(
    node: &'a SyntaxNode,
    src: &'a str,
) -> Option<Vec<(&'a str, Span)>> {
    match node.kind {
        // A lone name: `List<Int, n>`. A generic application or a `::` path is
        // not a value spelling.
        SyntaxKind::TypeExpr => {
            if first_node_of_kind(node, SyntaxKind::GenericArgs).is_some() {
                return None;
            }
            let path = first_node_of_kind(node, SyntaxKind::TypePath)?;
            let idents = ident_tokens(path, src);
            match idents.as_slice() {
                // A `::`-qualified path is not a value spelling — the
                // cross-module type-position axis is a later slice everywhere.
                [_single] => Some(idents),
                _ => None,
            }
        }
        // Arithmetic: `sa + sb`, `2 * n`, `(n - 1)`. Literals contribute no
        // name; every operand name does, at whatever depth it sits.
        // A projection `a.size` binds nothing and is bound by no binder: a
        // parameter scope answers for it (`param_args`).
        SyntaxKind::GenericValueExpr if ck_syntax::is_projection_atom(node) => None,
        SyntaxKind::GenericValueExpr => {
            let mut names = Vec::new();
            for child in &node.children {
                match child {
                    SyntaxChild::Node(n) => names.extend(value_slot_names(n.as_ref(), src)?),
                    SyntaxChild::Token(t) if t.kind == SyntaxKind::Ident => {
                        names.push((tok_text(t.span, src), t.span));
                    }
                    SyntaxChild::Token(_) => {}
                }
            }
            Some(names)
        }
        _ => None,
    }
}

/// Whether every name `node` spells in a value slot is **bound** — by a value
/// binder in `binders`, or by a module `const` the fold settled. This is the one
/// rule E0742 enforces, and it reads the same in a signature, an impl head, a
/// field, and a `where`-clause, because none of those is a question it asks.
///
/// A **type** binder does not count: `T` in a value slot is a type where a
/// number is required, which is the refusal E0742 exists for.
pub(crate) fn value_slot_names_are_bound(
    node: &SyntaxNode,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
    binders: GenericParamMap<'_>,
) -> bool {
    let Some(names) = value_slot_names(node, src) else {
        return false;
    };
    if names.is_empty() {
        return false;
    }
    names.into_iter().all(|(text, _)| {
        let sym = interner.intern(text);
        binders.iter().any(|b| b.name == sym && b.is_value())
            || settled_const(sym, scope, interner).is_some()
    })
}

/// The non-negative integer a module `const` named `sym` folded to, if the name
/// binds a `const` at all. The same registry [`value_slot_const`] reads — one
/// number, not two agreeing lookups.
fn settled_const(sym: Symbol, scope: &ModuleScope, interner: &Interner) -> Option<u64> {
    let ck_hir::ItemRef::Const(id) = scope.lookup(sym)?.item else {
        return None;
    };
    u64::try_from(interner.const_int(id)?).ok()
}

/// The `Ident` tokens directly under `node`, with their spans.
fn ident_tokens<'a>(node: &'a SyntaxNode, src: &'a str) -> Vec<(&'a str, Span)> {
    node.children
        .iter()
        .filter_map(|child| match child {
            SyntaxChild::Token(t) if t.kind == SyntaxKind::Ident => {
                Some((tok_text(t.span, src), t.span))
            }
            _ => None,
        })
        .collect()
}

/// The source text a token span covers.
fn tok_text(span: Span, src: &str) -> &str {
    &src[span.start.to_usize()..span.end.to_usize()]
}
