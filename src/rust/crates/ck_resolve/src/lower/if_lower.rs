//! Surface-`if` lowering — the desugar of `if cond { … } else { … }` into the
//! [`ExprKind::Match`] the rest of the pipeline already runs.
//!
//! **`if` is sugar, not vocabulary.** CkLang's one branch primitive is `match`
//! (`docs/current-state.md` §"Value-position `match` on a scalar"): the type
//! stage derives exhaustiveness from arm coverage (TY7/E0719) and `ck_lower`
//! lays the decision tree as Floor IR blocks. Surface `if` adds no `SyntaxKind`,
//! no [`ck_hir::ExprKind`], no `floor_ir` form and no codegen arm — it is one
//! rewrite in this file, and every stage downstream sees a `match` it already
//! knew how to run.
//!
//! ## The shape, and why it is a guard rather than `true` / `false` arms
//!
//! The textbook desugar is `match cond { true -> then, false -> else }`, and it
//! is **not writable here**: [`ck_hir::PatternKind::Literal`] carries no value.
//! Its value is re-read from the source text at the pattern's span, twice and
//! independently — `ck_types::prepared_body::prepare_pattern` (`span_text` →
//! `parse_lit`) and `ck_lower::lower::match_lower::read_pattern_const` (which
//! matches the literal strings `"true"` / `"false"`). That is the manifest-read
//! discipline the turbofish and `let`-annotation readers use, and it holds for
//! every pattern the *author* wrote. A synthesized `true` arm has no `true` in
//! the source to point at, so there is no honest span to give it.
//!
//! So the desugar binds instead of testing:
//!
//! ```text
//! if cond { then } else { else }   ==>   match cond { g when g -> then, _ -> else }
//! ```
//!
//! `g` is a synthetic binder ([`super::Lowering::fresh_local`]) — the condition
//! is evaluated **once** into it, and the guard reads it back. Nothing in that
//! shape reads source text: a `Binder` pattern, a `Wildcard` pattern, and a
//! `Ref(Local)` are all self-describing. Every stage is already built for it:
//!
//! - `ck_types::match_check` seeds the arm's binders, then synths the guard —
//!   `g` types as the scrutinee's `Bool`. A **guarded arm contributes no
//!   coverage**, so exhaustiveness rests entirely on the trailing `_`, which is
//!   the residual cover. No E0719, no E0721.
//! - `ck_lower::lower::match_lower` already handles precisely this arm shape:
//!   *"a guarded residual matches unconditionally — straight to the guard"*, and
//!   a failed guard **falls through to the next arm's test block**. That is an
//!   if/else CFG exactly.
//!
//! ## The `else`-less form — a guard, not a `Unit` value
//!
//! `if cond { then }` lowers with an **empty block** (`{ }` — no statements, no
//! tail) as the else arm's body. Both arms then produce **nothing**, and that is
//! the point: `Unit` is absence in the Floor IR, not a zero-width value, so the
//! match `ck_lower` builds merges with **no value param** at all (the statement
//! form — see `ck_lower`'s `lower/match_lower.rs`). A guard needs a branch, not
//! a value, and asking it for one is what used to make this shape unlowerable.
//!
//! The arms must still agree in type, so a bare `if` whose then-branch yields a
//! value is a type error at the arm-union, reported by the type stage rather
//! than special-cased here.
//!
//! An `else if` chain needs no code at all: the parser nests an `IfExpr` inside
//! the `ElseBranch`, so [`Self::lower_if`] recurses through
//! [`super::Lowering::lower_expr`] and each link becomes one more nested match.

use ck_hir::{Arm, ExprId, ExprKind, Pattern, PatternKind, Resolution};
use ck_span::Span;
use ck_syntax::{IfExpr, SyntaxNode};

use super::Lowering;

impl Lowering<'_> {
    /// Lower an `IfExpr` to the two-arm `match` described in the module doc. A
    /// parser-recovered `if` missing its condition (E0048) or its then-block
    /// (E0080) keeps a spanned `Unsupported` so the tree stays total.
    pub(super) fn lower_if(&mut self, node: &SyntaxNode, span: Span) -> ExprId {
        let Some(if_expr) = IfExpr::from_node(node) else {
            return self.builder.alloc(ExprKind::Unsupported, span);
        };
        let (Some(cond_node), Some(then_node)) = (if_expr.condition(), if_expr.then_branch())
        else {
            return self.builder.alloc(ExprKind::Unsupported, span);
        };

        // The condition is the scrutinee — evaluated once, bound to `g`, and
        // read back by the guard. Both synthetic nodes take the condition's own
        // span: they ARE the condition, from the reader's point of view.
        let scrutinee = self.lower_expr(cond_node);
        let cond_span = cond_node.span;
        let binder = self.fresh_local();
        let guard = self
            .builder
            .alloc(ExprKind::Ref(Resolution::Local(binder)), cond_span);
        let then_body = self.lower_expr(then_node);

        // No `else` → the `Unit` an empty block yields, spanned at the whole
        // `if` (there is no else-branch source to point at).
        let (else_body, else_span) = match if_expr.else_branch() {
            Some(e) => (self.lower_expr(e), e.span),
            None => (
                self.builder.alloc(
                    ExprKind::Block {
                        stmts: Vec::new(),
                        tail: None,
                    },
                    span,
                ),
                span,
            ),
        };

        let arms = vec![
            Arm {
                pattern: Pattern {
                    kind: PatternKind::Binder(binder),
                    span: cond_span,
                },
                guard: Some(guard),
                body: then_body,
            },
            Arm {
                pattern: Pattern {
                    kind: PatternKind::Wildcard,
                    span: else_span,
                },
                guard: None,
                body: else_body,
            },
        ];
        self.builder
            .alloc(ExprKind::Match { scrutinee, arms }, span)
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{lower_first_fn, root_block};
    use ck_hir::{Body, ExprId, ExprKind, Lit, LocalId, PatternKind, Resolution};

    /// The two arms of the `match` an `if` lowered to, as
    /// `(binder, guard, then_body, else_body)`.
    fn if_match(body: &Body, id: ExprId) -> (LocalId, ExprId, ExprId, ExprId) {
        let ExprKind::Match { arms, .. } = &body.expr(id).kind else {
            panic!("`if` should lower to a Match, got {:?}", body.expr(id).kind);
        };
        assert_eq!(arms.len(), 2, "an `if` desugars to exactly two arms");
        let PatternKind::Binder(binder) = arms[0].pattern.kind else {
            panic!(
                "the then-arm binds the condition, got {:?}",
                arms[0].pattern.kind
            );
        };
        assert_eq!(
            arms[1].pattern.kind,
            PatternKind::Wildcard,
            "the else-arm is the unguarded residual that carries exhaustiveness",
        );
        assert!(
            arms[1].guard.is_none(),
            "a guard on the residual would leave the match inexhaustive",
        );
        (
            binder,
            arms[0].guard.expect("the then-arm is guarded"),
            arms[0].body,
            arms[1].body,
        )
    }

    #[test]
    fn lowers_if_else_to_a_guarded_two_arm_match() {
        // `if c { 1 } else { 0 }` — the condition is the scrutinee, bound once
        // to a synthetic local the guard reads back.
        let body = lower_first_fn("mod M\nfn f(c: Bool) -> Int { if c { 1 } else { 0 } }\n");
        let (_, tail) = root_block(&body);
        let root = tail.expect("the `if` is the trailing expression");
        let ExprKind::Match { scrutinee, .. } = &body.expr(root).kind else {
            panic!("expected a Match");
        };
        assert_eq!(
            body.expr(*scrutinee).kind,
            ExprKind::Ref(Resolution::Local(LocalId(0))),
            "the condition is the scrutinee — evaluated once, not twice",
        );
        let (binder, guard, then_body, else_body) = if_match(&body, root);
        assert_eq!(
            body.expr(guard).kind,
            ExprKind::Ref(Resolution::Local(binder)),
            "the guard reads the binder the pattern bound",
        );
        // Each branch is its `{ … }` block, kept whole — the desugar moves the
        // branches, it does not unwrap them.
        for (which, id) in [("then", then_body), ("else", else_body)] {
            let ExprKind::Block { tail, .. } = &body.expr(id).kind else {
                panic!(
                    "the {which}-branch is its block, got {:?}",
                    body.expr(id).kind
                );
            };
            let tail = tail.expect("the branch block yields its trailing literal");
            assert_eq!(body.expr(tail).kind, ExprKind::Lit(Lit::Int));
        }
    }

    #[test]
    fn a_synthetic_binder_never_collides_with_a_source_binder() {
        // Two `let`s take locals 0 and 1 (the param takes none of the pattern
        // slots here — it is `LocalId(0)`), so the `if`'s binder must land
        // above every one of them.
        let body = lower_first_fn(
            "mod M\nfn f(c: Bool) -> Int { let a = 1; let b = 2; if c { a } else { b } }\n",
        );
        let (stmts, tail) = root_block(&body);
        assert_eq!(stmts.len(), 2, "two `let` statements");
        let (binder, _, _, _) = if_match(&body, tail.expect("trailing `if`"));
        assert!(
            binder.0 >= 3,
            "the synthetic binder ({binder:?}) must sit above the param and \
             both `let` binders",
        );
    }

    #[test]
    fn each_if_in_a_body_gets_its_own_binder() {
        // A nested chain: the outer `if`, then the `else if` inside its
        // `ElseBranch`. Sharing one binder would make the inner test read the
        // outer condition.
        let body = lower_first_fn(
            "mod M\nfn f(c: Bool, d: Bool) -> Int { if c { 1 } else if d { 2 } else { 0 } }\n",
        );
        let (_, tail) = root_block(&body);
        let (outer, _, _, outer_else) = if_match(&body, tail.expect("trailing `if`"));
        let (inner, _, _, _) = if_match(&body, outer_else);
        assert_ne!(
            outer, inner,
            "the `else if` link must bind its own condition",
        );
    }

    #[test]
    fn an_else_less_if_takes_an_empty_block_as_its_else() {
        let body = lower_first_fn("mod M\nfn f(c: Bool) -> Unit { if c { } }\n");
        let (_, tail) = root_block(&body);
        let (_, _, _, else_body) = if_match(&body, tail.expect("trailing `if`"));
        let ExprKind::Block { stmts, tail } = &body.expr(else_body).kind else {
            panic!(
                "the synthesized else is a block, got {:?}",
                body.expr(else_body).kind
            );
        };
        assert!(
            stmts.is_empty() && tail.is_none(),
            "the synthesized else is the empty (Unit) block",
        );
    }
}
