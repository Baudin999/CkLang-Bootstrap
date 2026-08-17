//! Loop lowering (MA1.1) — `while<N>` / `for` / range CST → HIR, split out of
//! [`super`] (the pass) so `mod.rs` stays under the R3 per-file line cap,
//! mirroring `match_lower` / `operators` / `nonlocal`. The methods are
//! `impl Lowering` blocks over the same struct.

use ck_hir::{ExprId, ExprKind, Pattern, PatternKind, Resolution, Stmt, StmtKind};
use ck_span::Span;
use ck_syntax::{ForStmt, RangeExpr, SyntaxKind, SyntaxNode, WhileStmt};

use super::Lowering;

impl Lowering<'_> {
    /// Lower a statement-position loop (`for` / `while<N>`) into an
    /// expression STATEMENT — never the block's tail: iteration is a
    /// statement and both loops are `Unit` (`docs/syntax.md` §Loops;
    /// `while` statement-shaped since MA1.1b). Caller asserts `item` is a
    /// `ForStmt` or `WhileStmt` node.
    pub(super) fn lower_loop_stmt(&mut self, item: &SyntaxNode) -> Stmt {
        let id = match item.kind {
            SyntaxKind::WhileStmt => self.lower_while(item, item.span),
            _ => self.lower_for(item, item.span),
        };
        Stmt {
            kind: StmtKind::Expr(id),
            span: item.span,
        }
    }

    /// Lower a `while<N> cond { body }` expression to [`ExprKind::While`],
    /// carrying the declared bound `N` (read off the CST `WhileBound` marker,
    /// the `recursion_depth` reader shape). A parser-recovered loop missing
    /// its condition or body keeps a spanned `Unsupported` in the empty slot
    /// so the tree stays total; a missing/malformed bound carries `None`
    /// (E0123/E0124 already diagnosed — fail-soft, no cascade).
    ///
    /// A bound spelled as a module `const` (`while<MAX_FILES>`) is the same
    /// number by a different spelling: the marker holds an ordinary path node,
    /// already name-resolved, and its `const`'s folded value comes from the one
    /// place such a value lives (`ck_hir::const_scalar`). A const that did not
    /// fold, or one that folded to a negative, carries `None` — the honest
    /// "no bound" the later pass refuses on, never a guessed iteration count.
    pub(super) fn lower_while(&mut self, node: &SyntaxNode, span: Span) -> ExprId {
        let w = WhileStmt::from_node(node);
        let bound = w.and_then(|w| w.bound(self.src)).or_else(|| {
            let path = w.and_then(|w| w.bound_path())?;
            let Resolution::Item(ck_hir::ItemRef::Const(id)) = self.lookup_ref(path) else {
                return None;
            };
            u64::try_from(self.interner.const_int(id)?).ok()
        });
        let condition = match w.and_then(|w| w.condition()) {
            Some(c) => self.lower_expr(c),
            None => self.builder.alloc(ExprKind::Unsupported, span),
        };
        let body = match w.and_then(|w| w.body()) {
            Some(b) => self.lower_expr(b),
            None => self.builder.alloc(ExprKind::Unsupported, span),
        };
        self.builder.alloc(
            ExprKind::While {
                bound,
                condition,
                body,
            },
            span,
        )
    }

    /// Lower a `for pattern in iterable { body }` to [`ExprKind::For`]. The
    /// binder is the full [`Pattern`] language primitive (the shared
    /// [`Self::lower_pattern`], exactly as a `let` binder lowers); the
    /// iterable lowers before it in source order (it is evaluated outside
    /// the binder's scope — the resolver's N3 walk already scoped it that
    /// way). Missing pieces (parser recovery) keep spanned placeholders.
    pub(super) fn lower_for(&mut self, node: &SyntaxNode, span: Span) -> ExprId {
        let f = ForStmt::from_node(node);
        let iterable = match f.and_then(|f| f.iterable()) {
            Some(i) => self.lower_expr(i),
            None => self.builder.alloc(ExprKind::Unsupported, span),
        };
        let pattern = match f.and_then(|f| f.pattern()) {
            Some(p) => self.lower_pattern(p),
            None => Pattern {
                kind: PatternKind::Other,
                span,
            },
        };
        let body = match f.and_then(|f| f.body()) {
            Some(b) => self.lower_expr(b),
            None => self.builder.alloc(ExprKind::Unsupported, span),
        };
        self.builder.alloc(
            ExprKind::For {
                pattern,
                iterable,
                body,
            },
            span,
        )
    }

    /// Lower an `a..b` / `a..=b` range to [`ExprKind::Range`]. The two
    /// endpoints lower in source order; a parser-recovered range missing an
    /// endpoint keeps a spanned `Unsupported` in the empty slot. The range's
    /// one legal position (a `for` iterable) and its endpoint typing are the
    /// type stage's job (E0734/E0735), not lowering's.
    pub(super) fn lower_range(&mut self, node: &SyntaxNode, span: Span) -> ExprId {
        let r = RangeExpr::from_node(node);
        let start = match r.and_then(|r| r.start()) {
            Some(s) => self.lower_expr(s),
            None => self.builder.alloc(ExprKind::Unsupported, span),
        };
        let end = match r.and_then(|r| r.end()) {
            Some(e) => self.lower_expr(e),
            None => self.builder.alloc(ExprKind::Unsupported, span),
        };
        let inclusive = r.is_some_and(|r| r.inclusive());
        self.builder.alloc(
            ExprKind::Range {
                start,
                end,
                inclusive,
            },
            span,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{lower_first_fn, root_block};
    use ck_hir::{ExprKind, Lit, LocalId, PatternKind, Resolution, StmtKind};

    #[test]
    fn while_lowers_with_bound_condition_and_body() {
        // `while<8> c { g(); } 42` — statement-shaped since MA1.1b (the
        // closing `}` terminates it, like `for`): the loop lowers to an
        // expression STATEMENT holding `ExprKind::While` — carrying the
        // declared bound (read off the CST `WhileBound` marker), the
        // condition Ref, and the body block — and the block's tail stays
        // the trailing `42` (the loop is never the tail).
        let body = lower_first_fn(
            "mod M\nfn f(c: Bool) -> Int { while<8> c { g(); } 42 }\n\nfn g() -> Unit { }\n",
        );
        let (stmts, tail) = root_block(&body);
        assert_eq!(stmts.len(), 1, "the while is one statement");
        let StmtKind::Expr(id) = &stmts[0].kind else {
            panic!("expected an expr statement, got {:?}", stmts[0].kind);
        };
        let ExprKind::While {
            bound,
            condition,
            body: loop_body,
        } = &body.expr(*id).kind
        else {
            panic!("expected While, got {:?}", body.expr(*id).kind);
        };
        assert_eq!(*bound, Some(8), "the declared bound is CARRIED");
        assert_eq!(
            body.expr(*condition).kind,
            ExprKind::Ref(Resolution::Local(LocalId(0))),
            "condition resolves to the `c` param",
        );
        assert!(
            matches!(body.expr(*loop_body).kind, ExprKind::Block { .. }),
            "body lowers as a block",
        );
        assert_eq!(
            body.expr(tail.expect("tail")).kind,
            ExprKind::Lit(Lit::Int),
            "the trailing 42 stays the block's tail",
        );
    }

    #[test]
    fn for_in_statement_position_lowers_as_a_statement_never_the_tail() {
        // `for x in xs { … } 42` — the loop is an expression STATEMENT
        // (`for` evaluates to Unit; iteration is a statement), so the block's
        // tail stays the trailing `42` and the loop is not silently dropped.
        let body = lower_first_fn(
            "mod M\nfn f(xs: List<Int, 4>) -> Int { for x in xs { g(x); } 42 }\n\nfn g(n: Int) -> Unit { }\n",
        );
        let (stmts, tail) = root_block(&body);
        assert_eq!(stmts.len(), 1, "the for is one statement");
        let StmtKind::Expr(id) = &stmts[0].kind else {
            panic!("expected an expr statement, got {:?}", stmts[0].kind);
        };
        let ExprKind::For {
            pattern, iterable, ..
        } = &body.expr(*id).kind
        else {
            panic!("expected For, got {:?}", body.expr(*id).kind);
        };
        assert!(
            matches!(pattern.kind, PatternKind::Binder(_)),
            "the binder rides the shared Pattern primitive",
        );
        assert_eq!(
            body.expr(*iterable).kind,
            ExprKind::Ref(Resolution::Local(LocalId(0))),
            "iterable resolves to the `xs` param",
        );
        assert_eq!(
            body.expr(tail.expect("tail")).kind,
            ExprKind::Lit(Lit::Int),
            "the trailing 42 stays the block's tail",
        );
    }

    #[test]
    fn range_iterable_lowers_to_a_range_node() {
        // `for x in 0..5 { … }` — the iterable lowers to `ExprKind::Range`
        // with both endpoints and the exclusivity flag; `0..=5` flips it.
        for (src_range, inclusive) in [("0..5", false), ("0..=5", true)] {
            let src = format!(
                "mod M\nfn f() -> Unit {{ for x in {src_range} {{ g(x); }} }}\n\nfn g(n: Int) -> Unit {{ }}\n"
            );
            let body = lower_first_fn(&src);
            let (stmts, _) = root_block(&body);
            let StmtKind::Expr(id) = &stmts[0].kind else {
                panic!("expected an expr statement");
            };
            let ExprKind::For { iterable, .. } = &body.expr(*id).kind else {
                panic!("expected For");
            };
            let ExprKind::Range {
                start,
                end,
                inclusive: got,
            } = &body.expr(*iterable).kind
            else {
                panic!(
                    "expected Range iterable, got {:?}",
                    body.expr(*iterable).kind
                );
            };
            assert_eq!(*got, inclusive, "inclusivity for {src_range}");
            assert_eq!(body.expr(*start).kind, ExprKind::Lit(Lit::Int));
            assert_eq!(body.expr(*end).kind, ExprKind::Lit(Lit::Int));
        }
    }
}
