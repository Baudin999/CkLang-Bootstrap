//! **Generic-argument slotting** — how a `GenericArgs` list is paired against
//! its head's declared parameters, and what may legally fill a VALUE slot.
//!
//! Split out of `lift.rs` (architectural rule R3, the file-length cap) as the unit it
//! already was: every function here answers one question — *given a head's
//! [`GenericParamDecl`]s, what `Ty` does each argument node contribute, and to
//! which slot?* The two `value_slot_*` recognisers are the shared predicate
//! [`crate::param_args`] re-runs, so what CHECKS and what LIFTS can never
//! disagree about whether a slot is filled.

use ck_hir::{GenericParamDecl, Interner, ItemRef, ModuleScope, ParamKind, Symbol};
use ck_syntax::{SyntaxChild, SyntaxKind, SyntaxNode, TypeRef};

use crate::lift::{
    GenericParamMap, first_node_of_kind, lift_required_type_ref, parse_int_literal,
    resolve_named_type, type_path_segments,
};
use crate::{ConstValue, ParamBound, Ty};

/// Lift a [`GenericArgs`](SyntaxKind::GenericArgs) list into the `args` of a
/// nominal, in source order. Each slot is one of:
///
/// - a **type argument** — a [`TypeExpr`](SyntaxKind::TypeExpr) /
///   [`UnionType`](SyntaxKind::UnionType) node, lifted recursively;
/// - a **value argument** — an `IntLit` token (`12` in `List<Int, 12>`),
///   lifted to a [`Ty::Value`] that pins the named lowercase value parameter at
///   this position. The parameter's name and declared type come from the head
///   type's [`generic_params`](Interner::generic_params); the declared type is
///   resolved against module scope here (where the full scope exists);
/// - a **value argument spelled by a name** — a path node that is not a type at
///   all: a concrete tag ([`value_slot_tag`], `Money<USD>`) or a module `const`
///   the closure's fold settled ([`value_slot_const`], `List<byte, WINDOW>`).
///   Both are tried before the ordinary type lift, because both look like a
///   type expression to the parser and neither is one;
/// - a **value argument spelled as arithmetic** — a
///   [`GenericValueExpr`](SyntaxKind::GenericValueExpr) node the same fold
///   settles ([`value_slot_expr`], `List<byte, 64 * 2>`).
///
/// `String` / `_` value-or-wildcard slots are not yet lifted (string-valued
/// parameters and inference holes are later slices); they contribute
/// [`Ty::Unknown`], which is fail-soft and absorbing.
///
/// **Every argument advances the cursor**, whatever it turned out to be. Slot
/// `k` is the `k`-th argument as written, so an argument this lift has no
/// reading for costs its own slot and never a sibling's.
pub(crate) fn lift_generic_args(
    args_node: &SyntaxNode,
    head: ck_hir::TypeId,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
    generics: GenericParamMap<'_>,
) -> Vec<Ty> {
    // Snapshot the head's params (small, `Copy`) so the immutable borrow ends
    // before the recursive lift takes `interner` mutably.
    let params: Vec<GenericParamDecl> = interner.generic_params(head).to_vec();
    let mut args = Vec::new();
    let mut slot = 0usize;
    for child in &args_node.children {
        match child {
            SyntaxChild::Node(n) => {
                // A value parameter filled by a bare variant name (`Money<USD>`)
                // is a concrete tag, not a type argument (`value_slot_tag`);
                // one filled by a module `const` name (`List<byte, WINDOW>`) is
                // that const's folded number (`value_slot_const`). Both look
                // like a type expression to the parser and are neither.
                // A parameter of the enclosing signature comes first: it is
                // the innermost scope, so it shadows a like-named `const`.
                if let Some(bound) =
                    value_slot_param(n.as_ref(), params.get(slot), src, scope, interner, generics)
                {
                    args.push(bound);
                } else if let Some(binder) =
                    value_slot_binder(n.as_ref(), params.get(slot), src, scope, interner, generics)
                {
                    args.push(binder);
                } else if let Some(tag) =
                    value_slot_tag(n.as_ref(), params.get(slot), src, scope, interner)
                {
                    args.push(tag);
                } else if let Some(size) =
                    value_slot_const(n.as_ref(), params.get(slot), src, scope, interner)
                {
                    args.push(size);
                } else if let Some(size) =
                    value_slot_expr(n.as_ref(), params.get(slot), src, scope, interner)
                {
                    args.push(size);
                } else if let Some(tref) = TypeRef::from_node(n.as_ref()) {
                    args.push(lift_required_type_ref(tref, src, scope, interner, generics));
                } else {
                    // A node this lift has no reading for — an unfoldable
                    // `GenericValueExpr`, or any later node kind. It contributes
                    // `Unknown` (fail-soft; `param_args` fires the refusal) but
                    // it STILL FILLS ITS SLOT: dropping the argument silently
                    // slid every later argument one slot left, which is how a
                    // legitimate `Int` in `Pair2<1 + 1, Int>`'s TYPE slot came
                    // to be blamed for the VALUE parameter it never filled.
                    args.push(Ty::Unknown);
                }
                slot += 1;
            }
            SyntaxChild::Token(t) if t.kind == SyntaxKind::IntLit => {
                let text = &src[t.span.start.to_usize()..t.span.end.to_usize()];
                let value = ConstValue::Int(parse_int_literal(text));
                let (name, ty) = value_param_binding(params.get(slot), scope, interner);
                args.push(Ty::Value {
                    name,
                    ty: Box::new(ty),
                    value,
                });
                slot += 1;
            }
            // `Role<"Admin">` (string-valued) and `Sized<_, _>` (wildcard) are
            // later slices — fail-soft to `Unknown` for now.
            SyntaxChild::Token(t)
                if matches!(t.kind, SyntaxKind::StringLit | SyntaxKind::Underscore) =>
            {
                args.push(Ty::Unknown);
                slot += 1;
            }
            SyntaxChild::Token(_) => {}
        }
    }
    args
}

/// The nominal type of `id` at its **bare-name default bound** — the type a
/// bare `N` reference lifts to, built with [`arity_default_args`] (the paired
/// `type N = N<literal-args>` alias, e.g. bare `String` → `String<64>`). Used by
/// [`crate::newtype_ctor`] to type a constructor call `N(r)`'s result as the
/// same nominal a bare `N` annotation would: `let s: String = String(r)` binds
/// with no coercion. A `data` head is NOT expanded here (a constructor targets a
/// concrete newtype, never a variant union).
pub(crate) fn nominal_default_ty(
    id: ck_hir::TypeId,
    scope: &ModuleScope,
    interner: &mut Interner,
) -> Ty {
    Ty::nominal(id, arity_default_args(id, scope, interner))
}

/// The bare-name instantiation of a type with a registered
/// same-name-by-arity default (`type N = N<literal-args>` declared beside a
/// parameterized `N` — root `Types.ck` locked rule, owner 2026-07-11). Each
/// stored literal builds its slot's [`Ty::Value`] through the SAME
/// [`value_param_binding`] the explicit `N<literal-args>` spelling takes in
/// [`lift_generic_args`], so bare `N` and `N<literal-args>` produce the
/// identical type — alias transparency, not a wrapper. Empty when no default
/// is registered.
pub(crate) fn arity_default_args(
    head: ck_hir::TypeId,
    scope: &ModuleScope,
    interner: &mut Interner,
) -> Vec<Ty> {
    let Some(values) = interner.arity_default(head) else {
        return Vec::new();
    };
    let values: Vec<u64> = values.to_vec();
    let params: Vec<GenericParamDecl> = interner.generic_params(head).to_vec();
    values
        .into_iter()
        .enumerate()
        .map(|(slot, value)| {
            let (name, ty) = value_param_binding(params.get(slot), scope, interner);
            Ty::Value {
                name,
                ty: Box::new(ty),
                value: ConstValue::Int(value),
            }
        })
        .collect()
}

/// The `(name, declared-type)` of the value parameter at a use-site value slot.
/// Reads the parameter's name and declared-type head from `param` (the head
/// type's [`GenericParamDecl`] at this position) and resolves the declared type
/// against module scope. A missing or non-value parameter (a value argument
/// where a type parameter was declared — a kind mismatch a later TY check
/// diagnoses) falls soft to an empty name and [`Ty::Unknown`].
pub(crate) fn value_param_binding(
    param: Option<&GenericParamDecl>,
    scope: &ModuleScope,
    interner: &mut Interner,
) -> (Symbol, Ty) {
    match param {
        Some(GenericParamDecl {
            name,
            kind: ParamKind::Value { ty },
        }) => (*name, resolve_named_type(*ty, scope, interner)),
        _ => (interner.intern(""), Ty::Unknown),
    }
}

/// The concrete-**tag** [`Ty::Value`] for a value slot filled by a nullary
/// `data` variant naming a value of the parameter's declared type — the
/// `Money<USD>` case (`plan_parameters.md` §0, `plan_coherence.md` §1b).
///
/// A value parameter (`currency: Currency`) may be pinned not only by a literal
/// (`String<5>`) but by a **concrete tag**: a bare variant of the parameter's
/// declared `data` union (`USD`, a nullary variant of `Currency`). The variant's
/// own [`TypeId`] is the value's identity, so `Money<USD>` and `Money<EUR>` carry
/// distinct [`ConstValue::Tag`]s — the discriminant that makes them distinct
/// types and distinct coherence rows.
///
/// Returns `None` (deferring to the ordinary type-argument lift) unless: `param`
/// is a value parameter, its declared type resolves to a `data` type, and `node`
/// is a path naming a **nullary** variant of that type — either **bare** (`USD`)
/// or **qualified** by the declared type (`Currency::USD`). The resolution is
/// scoped to the parameter's declared type — no cross-`data` variant search, so
/// it is unambiguous; a qualified head that names a *different* type is not a tag.
pub(crate) fn value_slot_tag(
    node: &SyntaxNode,
    param: Option<&GenericParamDecl>,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
) -> Option<Ty> {
    let (name, decl_ty) = value_param_binding(param, scope, interner);
    let Ty::Nominal { id: parent, .. } = decl_ty else {
        return None;
    };
    // Only a `Name` / `Parent::Name` path (no generic arguments) can name a tag.
    if node.kind != SyntaxKind::TypeExpr
        || first_node_of_kind(node, SyntaxKind::GenericArgs).is_some()
    {
        return None;
    }
    let path = first_node_of_kind(node, SyntaxKind::TypePath)?;
    let segments = type_path_segments(path, src);
    // Bare `USD`, or `Currency::USD` qualified by the parameter's declared type.
    let tag_name = match segments.as_slice() {
        [tag] => *tag,
        [head, tag] if *head == interner.resolve(interner.type_data(parent).name) => *tag,
        _ => return None,
    };
    let tag_sym = interner.intern(tag_name);
    let vid = interner
        .data_info(parent)?
        .variants
        .iter()
        .find(|v| v.name == tag_sym && v.payload_arity == 0)
        .map(|v| v.type_id)?;
    Some(Ty::Value {
        name,
        ty: Box::new(decl_ty),
        value: ConstValue::Tag(vid),
    })
}

/// The [`Ty::Value`] for a value slot filled by a **module `const` name** —
/// `List<byte, WINDOW>`, `String<NAME_MAX>`, `Ring<PAGE>`.
///
/// Law 1 says every size is a number the compiler computes from source; a
/// language whose whole claim is that cannot be one where a size may not be
/// SPELLED by the `const` that derives it. The value comes from the one place a
/// const's compile-time scalar lives — `link_project`'s fold, registered on the
/// interner ([`Interner::const_int`]) — so the number a size slot takes and the
/// number a *reference* to the same const lowers to are one number by
/// construction, never two agreeing passes.
///
/// Returns `None` (deferring to the ordinary type-argument lift, and to
/// [`crate::param_args`]'s E0742) unless: `param` is a value parameter, `node`
/// is a **single-segment** path with no generic arguments, that name binds a
/// `const` in the referencing module's scope, and the const folded to a
/// **non-negative** integer. A negative size names no capacity, so it is not
/// admitted here — the slot then reads as the ordinary non-literal it is.
///
/// A qualified `Mod::SIZE` is deliberately NOT read: the cross-module
/// *type-position* axis is a later slice everywhere in the lift (see
/// `param_args::single_head`), and admitting it here alone would make one slot
/// kind resolve across modules while its siblings did not.
///
/// A value slot spelled as ARITHMETIC (`List<byte, PAGE + 1>`) is
/// [`value_slot_expr`]'s; this recogniser reads only a lone name, because that
/// is the only shape the parser leaves as a `TypeExpr`.
pub(crate) fn value_slot_const(
    node: &SyntaxNode,
    param: Option<&GenericParamDecl>,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
) -> Option<Ty> {
    let Some(GenericParamDecl {
        kind: ParamKind::Value { .. },
        ..
    }) = param
    else {
        return None;
    };
    // Only a bare `Name` (no generic arguments, no `::`) can name a const.
    if node.kind != SyntaxKind::TypeExpr
        || first_node_of_kind(node, SyntaxKind::GenericArgs).is_some()
    {
        return None;
    }
    let path = first_node_of_kind(node, SyntaxKind::TypePath)?;
    let segments = type_path_segments(path, src);
    let [name] = segments.as_slice() else {
        return None;
    };
    let sym = interner.intern(name);
    let ItemRef::Const(id) = scope.lookup(sym)?.item else {
        return None;
    };
    let value = u64::try_from(interner.const_int(id)?).ok()?;
    let (name, ty) = value_param_binding(param, scope, interner);
    Some(Ty::Value {
        name,
        ty: Box::new(ty),
        value: ConstValue::Int(value),
    })
}

/// The [`Ty::Value`] for a value slot spelled as **type-level arithmetic** —
/// `List<byte, 64 * 2>`, `Slot<PAGE + 1>`, `Ring<(PAGE - 1) + LEXEME>`.
///
/// The parser gives this shape its own node ([`SyntaxKind::GenericValueExpr`]),
/// which is a type reference under no reading — so before this recogniser
/// existed the argument was **dropped**, taking the slot cursor with it: every
/// later argument shifted one slot left and a perfectly good type argument was
/// blamed for the value parameter it never filled. Law 1 does not tolerate the
/// quieter half of that either — a `List<byte, WINDOW * 2>` whose expression the
/// compiler cannot settle must REFUSE, never absorb into an unbounded field.
///
/// The number comes from [`ck_resolve::fold_generic_value_expr`] — the module
/// `const` fold's own arithmetic frame, entered at its second CST shape, so the
/// number a size slot computes and the number the same arithmetic computes in a
/// `const` initializer are one evaluator's answer rather than two agreeing
/// implementations. `None` when the parameter is not a value parameter, the node
/// is not a value expression, or the expression does not fold — including the
/// **negative** result, which names no capacity; the slot then reads as the
/// gated non-literal it is and [`crate::param_args`] refuses it.
pub(crate) fn value_slot_expr(
    node: &SyntaxNode,
    param: Option<&GenericParamDecl>,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
) -> Option<Ty> {
    let Some(GenericParamDecl {
        kind: ParamKind::Value { .. },
        ..
    }) = param
    else {
        return None;
    };
    if node.kind != SyntaxKind::GenericValueExpr {
        return None;
    }
    let (name, ty) = value_param_binding(param, scope, interner);
    // The arithmetic runs at the slot's own scalar (`Size`), the type the
    // number is a value of.
    let repr = match &ty {
        Ty::Nominal { id, .. } => interner.leaf_repr(*id),
        _ => None,
    }
    .filter(|repr| !repr.float)?;
    let folded = ck_resolve::fold_generic_value_expr(node, src, (scope, repr), interner)?;
    let value = u64::try_from(folded).ok()?;
    Some(Ty::Value {
        name,
        ty: Box::new(ty),
        value: ConstValue::Int(value),
    })
}

/// The [`Ty::Value`] for a value slot that names a **parameter of the
/// enclosing signature** (`docs/05-control.md`, "A type may name an earlier
/// parameter" and "A bound may be an argument"): `bytes` in `List<byte,
/// bytes>` when `bytes: Size` is a parameter, or `a.size` when `a` is. The
/// value is [`ConstValue::Param`]: the caller's argument supplies the number,
/// and a stamp substitutes it.
///
/// `None` unless `param` is a value parameter and `node` is a lone name or a
/// projection whose head is a [`crate::GenericParamKind::Param`] binder in
/// `generics`. Whether that parameter may bound the slot (it is `Size`, it is
/// earlier, its type has that value parameter) is [`crate::param_args`]'s
/// question: the lift only reads what the source names.
pub(crate) fn value_slot_param(
    node: &SyntaxNode,
    param: Option<&GenericParamDecl>,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
    generics: GenericParamMap<'_>,
) -> Option<Ty> {
    let Some(GenericParamDecl {
        kind: ParamKind::Value { .. },
        ..
    }) = param
    else {
        return None;
    };
    let (head, field) = match ck_syntax::value_slot_projection(node) {
        Some((p, f)) => (
            &src[p.start.to_usize()..p.end.to_usize()],
            Some(&src[f.start.to_usize()..f.end.to_usize()]),
        ),
        None => (lone_name(node, src)?, None),
    };
    let name = interner.intern(head);
    let index = generics
        .iter()
        .rev()
        .find(|b| b.name == name)
        .and_then(crate::GenericParam::param_index)?;
    let field = field.map(|f| interner.intern(f));
    let (slot, ty) = value_param_binding(param, scope, interner);
    Some(Ty::Value {
        name: slot,
        ty: Box::new(ty),
        value: ConstValue::Param(ParamBound { index, name, field }),
    })
}

/// A value slot filled by a **value binder** in scope, `n` in `List<Int, n>`
/// inside `impl Counter<List<Int, n>>` (the head binds it by appearance). The
/// value is symbolic, [`ConstValue::Sym`] over the binder, the same form the
/// impl head's own lift gives it (`lift::impl_head`), and each stamp of the
/// method substitutes the call's number (`crate::StampSubst`).
///
/// `None` unless `param` is a value parameter and `node` is a lone name that
/// `generics` binds as a value.
pub(crate) fn value_slot_binder(
    node: &SyntaxNode,
    param: Option<&GenericParamDecl>,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
    generics: GenericParamMap<'_>,
) -> Option<Ty> {
    let Some(GenericParamDecl {
        kind: ParamKind::Value { .. },
        ..
    }) = param
    else {
        return None;
    };
    let name = interner.intern(lone_name(node, src)?);
    generics
        .iter()
        .rev()
        .find(|b| b.name == name)
        .filter(|b| b.is_value())?;
    let (slot, ty) = value_param_binding(param, scope, interner);
    Some(Ty::Value {
        name: slot,
        ty: Box::new(ty),
        value: ConstValue::Sym(crate::ConstExpr::Param(name)),
    })
}

/// The one name a value slot spells as a bare `TypeExpr` (`bytes`), or `None`
/// for a path, a generic application or any other node.
fn lone_name<'a>(node: &'a SyntaxNode, src: &'a str) -> Option<&'a str> {
    if node.kind != SyntaxKind::TypeExpr
        || first_node_of_kind(node, SyntaxKind::GenericArgs).is_some()
    {
        return None;
    }
    let path = first_node_of_kind(node, SyntaxKind::TypePath)?;
    match type_path_segments(path, src).as_slice() {
        [name] => Some(name),
        _ => None,
    }
}
