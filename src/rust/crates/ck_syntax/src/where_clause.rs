//! `where`-clause projection for `fn` declarations — the type-system's TY4
//! `where`-predicate check (`docs/impl/type-system/TY4-constraints-and-coherence.md`)
//! reads these.
//!
//! Lives in its own module so [`crate::bodies`] stays under the architectural
//! per-file line cap (R3) as the `FnDecl` accessor set grows — the same
//! one-responsibility-per-file split the crate already makes for `ast` /
//! `bodies` / `type_decls`.

use crate::{SyntaxChild, SyntaxNode, TypeRef, child_nodes};
use ck_lex::SyntaxKind;

/// One `where`-clause predicate (`T is Show`): the constrained type-expression
/// on the left of `is` and the bound type-expression on the right. Projected by
/// [`crate::ast::FnDecl::where_predicates`]; TY4 resolves the constrained side
/// to a generic-parameter `Var` and the bound side to a trait or concrete type.
#[derive(Debug, Clone, Copy)]
pub struct WherePredicate<'a> {
    /// The constrained type (the `T` in `T is Show`).
    pub constrained: TypeRef<'a>,
    /// The bound the constrained type must satisfy (the `Show` in `T is Show`).
    pub bound: TypeRef<'a>,
}

impl<'a> crate::ast::FnDecl<'a> {
    /// The fn's `where`-clause predicates, in source order. Each predicate is a
    /// `Constrained is Bound` pair (`T is Show`) projected as two [`TypeRef`]s.
    /// A non-generic fn or one with no `where` yields none.
    ///
    /// The parser keeps every predicate flat under one
    /// [`SyntaxKind::WhereClause`] node as `TypeExpr Is TypeExpr` triples,
    /// comma-separated (`ck_parser::parse_where_clause`). The two
    /// type-expression nodes of each triple are consecutive `TypeExpr` /
    /// `UnionType` children; pairing them in order recovers the predicate list
    /// without re-reading the `is` / `,` tokens. A trailing unpaired
    /// constrained side (a malformed `where T is` the parser recovered from) is
    /// dropped.
    #[must_use]
    pub fn where_predicates(&self) -> Vec<WherePredicate<'a>> {
        let Some(clause) = where_clause_node(self.node()) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let mut pending: Option<TypeRef<'a>> = None;
        for child in child_nodes(clause) {
            let Some(tref) = TypeRef::from_node(child) else {
                continue;
            };
            match pending.take() {
                Some(constrained) => out.push(WherePredicate {
                    constrained,
                    bound: tref,
                }),
                None => pending = Some(tref),
            }
        }
        out
    }
}

/// The fn's [`SyntaxKind::WhereClause`] child node, if it declares one.
fn where_clause_node(fn_node: &SyntaxNode) -> Option<&SyntaxNode> {
    fn_node.children.iter().find_map(|child| match child {
        SyntaxChild::Node(n) if n.kind == SyntaxKind::WhereClause => Some(n.as_ref()),
        _ => None,
    })
}
