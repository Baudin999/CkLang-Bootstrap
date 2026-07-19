//! The **impl-head type-argument lift** (const-parameterised impl generics,
//! OQ#25) — the one lift path that produces a **symbolic** [`ConstValue::Sym`]
//! value argument, and only for a generic impl head's value slot filled by a
//! value expression (`impl Concat<String<sa>, String<sb>, String<sa + sb>>`).
//! Every other shape, and every non-impl-head site, takes the ordinary
//! [`lift_required_type_ref`], so a symbolic value never escapes an impl head
//! (constraint E). A child module of `lift` so it reaches that module's private
//! slot-lift helpers (`value_param_binding`, `first_node_of_kind`, …) directly.

use ck_hir::{GenericParamDecl, Interner, ItemRef, ModuleScope, ParamKind, Symbol, TypeId};
use ck_syntax::{SyntaxChild, SyntaxKind, SyntaxNode, TypeRef};

use super::{
    first_node_of_kind, lift_required_type_ref, parse_int_literal, type_path_segments,
    value_param_binding,
};
use crate::{ConstExpr, ConstValue, Ty};

/// The glyph → resolved-method binding, read from the operator table (content)
/// and threaded to the impl-head lift so a `sa + sb` value expression records
/// the method [`Symbol`] `add` — never an operator glyph in the lifted form. A
/// small slice, one entry per declared infix operator; an empty slice is the
/// non-impl-head lift path (no value-expr slots to symbolize).
pub type GlyphMethods<'a> = &'a [(SyntaxKind, Symbol)];

/// The trivia [`SyntaxKind`]s that appear among a value-expression node's
/// children — skipped when reading the significant operands / operator.
const fn is_trivia_kind(k: SyntaxKind) -> bool {
    matches!(
        k,
        SyntaxKind::Whitespace
            | SyntaxKind::LineComment
            | SyntaxKind::BlockComment
            | SyntaxKind::DocComment
    )
}

/// Lift ONE impl-head type argument (`String<sa>`, `String<sa + sb>`, or an
/// ordinary concrete type) into a [`Ty`]. The value/type judgment is by the head
/// parameter's [`ParamKind`], never by the identifier's case; a head with no
/// symbolic slot defers to the ordinary lift so a concrete or literal head keeps
/// exactly its existing type.
pub(crate) fn lift_impl_head_arg(
    type_ref: TypeRef<'_>,
    glyph_methods: GlyphMethods<'_>,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
) -> Ty {
    let fallback =
        |interner: &mut Interner| lift_required_type_ref(type_ref, src, scope, interner, &[]);
    // Only a single `Name<…>` head can carry symbolic value slots; a union,
    // tuple, bare name, or scalar has none → the ordinary lift.
    if type_ref.is_union() || type_ref.is_tuple() {
        return fallback(interner);
    }
    let node = type_ref.node();
    let (Some(args_node), Some(path)) = (
        first_node_of_kind(node, SyntaxKind::GenericArgs),
        first_node_of_kind(node, SyntaxKind::TypePath),
    ) else {
        return fallback(interner);
    };
    let segments = type_path_segments(path, src);
    let [head] = segments.as_slice() else {
        return fallback(interner);
    };
    let Some(id) = resolve_head_type_id(head, scope, interner) else {
        return fallback(interner);
    };
    let params: Vec<GenericParamDecl> = interner.generic_params(id).to_vec();
    let (args, any_symbolic) =
        collect_head_args(args_node, &params, glyph_methods, src, scope, interner);
    if any_symbolic {
        Ty::nominal(id, args)
    } else {
        fallback(interner)
    }
}

/// Lift each generic-argument slot of an impl-head `Name<…>`, dispatching by the
/// head parameter's kind: a **value** slot filled by a value expression becomes a
/// [`ConstValue::Sym`] argument (the symbolic path); a literal a [`ConstValue::Int`];
/// a **type** slot the ordinary lift. Returns the lifted args and whether any
/// slot was symbolic (only then is the nominal built symbolically).
fn collect_head_args(
    args_node: &SyntaxNode,
    params: &[GenericParamDecl],
    glyph_methods: GlyphMethods<'_>,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
) -> (Vec<Ty>, bool) {
    let mut args = Vec::new();
    let mut slot = 0usize;
    let mut any_symbolic = false;
    for child in &args_node.children {
        match child {
            SyntaxChild::Node(n) => {
                let is_value = matches!(
                    params.get(slot),
                    Some(GenericParamDecl {
                        kind: ParamKind::Value { .. },
                        ..
                    })
                );
                if is_value {
                    if let Some(expr) = build_const_expr(n.as_ref(), glyph_methods, src, interner) {
                        let (name, ty) = value_param_binding(params.get(slot), scope, interner);
                        args.push(Ty::Value {
                            name,
                            ty: Box::new(ty),
                            value: ConstValue::Sym(expr),
                        });
                        any_symbolic = true;
                    } else {
                        args.push(Ty::Unknown);
                    }
                    slot += 1;
                } else if let Some(tref) = TypeRef::from_node(n.as_ref()) {
                    args.push(lift_required_type_ref(tref, src, scope, interner, &[]));
                    slot += 1;
                }
            }
            SyntaxChild::Token(t) if t.kind == SyntaxKind::IntLit => {
                let text = &src[t.span.start.to_usize()..t.span.end.to_usize()];
                let (name, ty) = value_param_binding(params.get(slot), scope, interner);
                args.push(Ty::Value {
                    name,
                    ty: Box::new(ty),
                    value: ConstValue::Int(parse_int_literal(text)),
                });
                slot += 1;
            }
            SyntaxChild::Token(t)
                if matches!(t.kind, SyntaxKind::StringLit | SyntaxKind::Underscore) =>
            {
                args.push(Ty::Unknown);
                slot += 1;
            }
            SyntaxChild::Token(_) => {}
        }
    }
    (args, any_symbolic)
}

/// Resolve a head identifier to its [`TypeId`] for the impl-head lift: the
/// module scope first, then the project-global nominal roster, then the
/// well-known value-type ids (`String` / `EmptyString`). `None` for a head that
/// names no parameterized type (a scalar, a `fn`, an unknown).
fn resolve_head_type_id(
    head: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
) -> Option<TypeId> {
    let sym = interner.intern(head);
    if let Some(ItemRef::Type(id)) = scope.lookup(sym).map(|e| e.item) {
        return Some(id);
    }
    if let Some(id) = interner.nominal_id(sym) {
        return Some(id);
    }
    match head {
        "String" => interner.string_id(),
        "EmptyString" => interner.empty_string_id(),
        _ => None,
    }
}

/// Build a [`ConstExpr`] from a value-expression CST node — a `TypeExpr` naming
/// a lone value parameter (`sa`), or a [`SyntaxKind::GenericValueExpr`] tree
/// (`sa + sb`, `2 * n`, `(sa + sb)`). The operator glyph is mapped to its
/// resolved method via `glyph_methods` (content), so the built form carries a
/// method [`Symbol`], never a glyph. Returns `None` for any shape outside this
/// closed sublanguage (fail-soft to a dropped row).
fn build_const_expr(
    node: &SyntaxNode,
    glyph_methods: GlyphMethods<'_>,
    src: &str,
    interner: &mut Interner,
) -> Option<ConstExpr> {
    match node.kind {
        // A lone value-parameter reference: `String<sa>`. A single-segment path
        // with no generic arguments is the parameter name; anything else is not
        // a value expression.
        SyntaxKind::TypeExpr => {
            if first_node_of_kind(node, SyntaxKind::GenericArgs).is_some() {
                return None;
            }
            let path = first_node_of_kind(node, SyntaxKind::TypePath)?;
            let segments = type_path_segments(path, src);
            let [name] = segments.as_slice() else {
                return None;
            };
            Some(ConstExpr::Param(interner.intern(name)))
        }
        SyntaxKind::GenericValueExpr => build_value_expr(node, glyph_methods, src, interner),
        _ => None,
    }
}

/// Build a [`ConstExpr`] from a [`SyntaxKind::GenericValueExpr`] tree node: a
/// binary application (two child nodes + an operator glyph → a `Call` on the
/// glyph's method), a parenthesised sub-expression (one child node), or an atom
/// leaf (a bare `Ident` → `Param`, an `IntLit` → `Lit`).
fn build_value_expr(
    node: &SyntaxNode,
    glyph_methods: GlyphMethods<'_>,
    src: &str,
    interner: &mut Interner,
) -> Option<ConstExpr> {
    let mut nodes: Vec<&SyntaxNode> = Vec::new();
    let mut op_kind: Option<SyntaxKind> = None;
    let mut atom: Option<(SyntaxKind, &str)> = None;
    for child in &node.children {
        match child {
            SyntaxChild::Node(n) => nodes.push(n.as_ref()),
            SyntaxChild::Token(t) => match t.kind {
                SyntaxKind::Ident | SyntaxKind::IntLit => {
                    atom = Some((t.kind, &src[t.span.start.to_usize()..t.span.end.to_usize()]));
                }
                // Parentheses are structure, not operators.
                SyntaxKind::LParen | SyntaxKind::RParen => {}
                k if !is_trivia_kind(k) => op_kind = Some(k),
                _ => {}
            },
        }
    }
    match nodes.as_slice() {
        // A binary application `lhs op rhs`.
        [lhs, rhs] => {
            let op = op_kind?;
            let method = glyph_methods
                .iter()
                .find(|(k, _)| *k == op)
                .map(|(_, m)| *m)?;
            Some(ConstExpr::Call {
                method,
                args: vec![
                    build_const_expr(lhs, glyph_methods, src, interner)?,
                    build_const_expr(rhs, glyph_methods, src, interner)?,
                ],
            })
        }
        // A parenthesised sub-expression.
        [inner] => build_const_expr(inner, glyph_methods, src, interner),
        // An atom leaf.
        [] => match atom? {
            (SyntaxKind::Ident, text) => Some(ConstExpr::Param(interner.intern(text))),
            (SyntaxKind::IntLit, text) => Some(ConstExpr::Lit(parse_int_literal(text))),
            _ => None,
        },
        _ => None,
    }
}
