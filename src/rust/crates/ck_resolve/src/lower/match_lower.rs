//! `match` / pattern lowering — the CST → owned-HIR projection for
//! [`ck_hir::ExprKind::Match`] and its arm [`Pattern`]s.
//!
//! Split out of [`super`] (`lower/mod.rs`) so each file stays under the R3
//! per-file line cap, mirroring `ck_syntax`'s `patterns.rs` split from
//! `bodies.rs`. The methods are an `impl super::Lowering` block over the same
//! per-body lowering state; a child module sees its parent's private fields and
//! helpers (`builder`, `lower_expr`, `binder_for_span`), so nothing in the
//! parent needs widening.
//!
//! The asserted type of a `: Type` pattern and the head path of a variant
//! pattern are **not** lowered here — the type stage (`ck_types`'s `match_check`)
//! reads them off the CST at the pattern's span, the manifest-read discipline
//! the turbofish reader uses. Lowering records only the binders the resolver
//! already allocated.

use ck_hir::{Arm, ExprId, ExprKind, LocalId, Pattern, PatternKind};
use ck_span::Span;
use ck_syntax::{
    Expr, FieldPattern, MatchArm, Pat, SyntaxNode, TypeAssertPattern, classify_expr, classify_pat,
};

use super::Lowering;

impl Lowering<'_> {
    /// Lower a `match scrutinee { arm* }` to [`ExprKind::Match`]. The scrutinee
    /// lowers in the enclosing scope; each arm lowers its pattern (binders +
    /// structural shape), its optional `when` guard, and its body. A malformed
    /// scrutinee (parser-recovered) keeps a spanned `Unsupported` so the tree
    /// stays total.
    pub(super) fn lower_match(&mut self, node: &SyntaxNode, span: Span) -> ExprId {
        let Expr::Match(m) = classify_expr(node) else {
            return self.builder.alloc(ExprKind::Unsupported, span);
        };
        let scrutinee = match m.scrutinee() {
            Some(s) => self.lower_expr(s),
            None => self.builder.alloc(ExprKind::Unsupported, span),
        };
        let arms: Vec<Arm> = m.arms().map(|arm| self.lower_arm(arm, span)).collect();
        self.builder
            .alloc(ExprKind::Match { scrutinee, arms }, span)
    }

    /// Lower one `pattern when guard? -> body` arm. A missing pattern or body
    /// (parser recovery) falls back to a spanned placeholder anchored at
    /// `fallback` (the enclosing match's span) so the projection invariant
    /// holds even for a degenerate arm.
    fn lower_arm(&mut self, arm: MatchArm<'_>, fallback: Span) -> Arm {
        let pattern = match arm.pattern() {
            Some(p) => self.lower_pattern(p),
            None => Pattern {
                kind: PatternKind::Other,
                span: fallback,
            },
        };
        let guard = arm.guard().map(|g| self.lower_expr(g));
        let body = match arm.body() {
            Some(b) => self.lower_expr(b),
            None => self.builder.alloc(ExprKind::Unsupported, pattern.span),
        };
        Arm {
            pattern,
            guard,
            body,
        }
    }

    /// Lower one pattern-position CST node to an owned [`Pattern`], resolving
    /// each binder to the [`LocalId`] the resolver allocated for it. The
    /// pattern's source span is preserved (projection invariant) so the type
    /// stage can recover the CST node for the manifest reads it needs (a
    /// `: Type` assertion, a variant head path).
    ///
    /// `pub(super)` because destructuring is a **language primitive**: a `let`
    /// binder ([`super::Lowering::lower_let`]) is the same [`Pattern`] a match arm
    /// binds, so the `let` lowering in the parent module reuses this one routine
    /// rather than re-deriving pattern shapes.
    pub(super) fn lower_pattern(&self, node: &SyntaxNode) -> Pattern {
        let kind = match classify_pat(node) {
            Pat::Wildcard => PatternKind::Wildcard,
            Pat::Literal => PatternKind::Literal,
            Pat::Ident(p) => p
                .name()
                .and_then(|n| self.binder_for_span(n.span))
                .map_or(PatternKind::Other, PatternKind::Binder),
            Pat::TypeAssert(t) => PatternKind::TypeAssert {
                binder: self.type_assert_binder(t),
            },
            Pat::Cons(c) => PatternKind::Variant {
                subpatterns: c.subpatterns().map(|s| self.lower_pattern(s)).collect(),
            },
            Pat::Field(fp) => return self.lower_field_pattern(fp, node.span),
            Pat::List(l) => PatternKind::List {
                elements: l.elements().map(|e| self.lower_pattern(e)).collect(),
            },
            Pat::Rest(r) => PatternKind::Rest {
                binder: r.binder().and_then(|n| self.binder_for_span(n.span)),
            },
            Pat::Other => PatternKind::Other,
        };
        Pattern {
            kind,
            span: node.span,
        }
    }

    /// The [`LocalId`] a `inner : Type` pattern binds — the binder of its inner
    /// identifier pattern, when the inner is a bare identifier. A non-identifier
    /// inner (a destructuring assertion) binds through its own sub-patterns and
    /// yields no single binder here.
    fn type_assert_binder(&self, t: TypeAssertPattern<'_>) -> Option<LocalId> {
        let inner = t.inner()?;
        let Pat::Ident(ident) = classify_pat(inner) else {
            return None;
        };
        self.binder_for_span(ident.name()?.span)
    }

    /// Lower one record-shaped sub-pattern slot (`name` pun or `name: pat`). The
    /// pun form binds `name`; the explicit form lowers its nested value pattern
    /// (the field name is a record field the type stage resolves, not a binder).
    fn lower_field_pattern(&self, fp: FieldPattern<'_>, span: Span) -> Pattern {
        match fp.value() {
            Some(inner) => self.lower_pattern(inner),
            None => Pattern {
                kind: fp
                    .name()
                    .and_then(|n| self.binder_for_span(n.span))
                    .map_or(PatternKind::Other, PatternKind::Binder),
                span,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{lower_first_fn, root_block};
    use ck_hir::{ExprKind, Lit, LocalId, PatternKind, Resolution};

    #[test]
    fn lowers_match_expression() {
        // `match m { Maybe::Some(s) -> 1, Maybe::None -> 0 }` lowers to an
        // `ExprKind::Match`: the scrutinee is the param local, and the two arms
        // carry a variant pattern each (the first binding a sub-pattern local).
        let body = lower_first_fn(
            "mod M\ndata Maybe { Some { val: Int }, None {} }\n\
             fn f(m: Maybe) -> Int { match m { Maybe::Some(s) -> 1, Maybe::None -> 0 } }\n",
        );
        let (_, tail) = root_block(&body);
        let ExprKind::Match { scrutinee, arms } = &body.expr(tail.expect("trailing match")).kind
        else {
            panic!("expected a Match, got {:?}", body.expr(tail.unwrap()).kind);
        };
        assert_eq!(
            body.expr(*scrutinee).kind,
            ExprKind::Ref(Resolution::Local(LocalId(0))),
            "scrutinee is the param local",
        );
        assert_eq!(arms.len(), 2, "two arms");
        let PatternKind::Variant { subpatterns } = &arms[0].pattern.kind else {
            panic!(
                "first arm is a variant pattern, got {:?}",
                arms[0].pattern.kind
            );
        };
        assert_eq!(subpatterns.len(), 1, "Maybe::Some(s) has one sub-pattern");
        assert!(
            matches!(subpatterns[0].kind, PatternKind::Binder(_)),
            "the sub-pattern binds `s`",
        );
        assert!(arms[0].guard.is_none(), "no guard on the first arm");
        assert_eq!(body.expr(arms[0].body).kind, ExprKind::Lit(Lit::Int));
    }

    #[test]
    fn lowers_type_assert_and_wildcard_arms() {
        // `match m { c: Maybe -> 1, _ -> 0 }` — a type-asserting arm binding
        // `c`, then a wildcard residual arm.
        let body = lower_first_fn(
            "mod M\ndata Maybe { Some { val: Int }, None {} }\n\
             fn f(m: Maybe) -> Int { match m { c: Maybe -> 1, _ -> 0 } }\n",
        );
        let (_, tail) = root_block(&body);
        let ExprKind::Match { arms, .. } = &body.expr(tail.expect("trailing match")).kind else {
            panic!("expected a Match");
        };
        assert!(
            matches!(
                arms[0].pattern.kind,
                PatternKind::TypeAssert { binder: Some(_) }
            ),
            "first arm asserts a type and binds `c`, got {:?}",
            arms[0].pattern.kind,
        );
        assert_eq!(
            arms[1].pattern.kind,
            PatternKind::Wildcard,
            "second arm is the wildcard residual",
        );
    }
}
