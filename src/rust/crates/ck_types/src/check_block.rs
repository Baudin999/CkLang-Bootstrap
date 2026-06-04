//! Block- and `let`-statement synthesis methods of the body [`Walker`]. Split
//! out of `check.rs` (which keeps the dispatch, call-checking, and generic
//! instantiation) so both files stay under the R3 per-file line-count cap,
//! mirroring [`crate::check_lit`].
//!
//! The block walk is where TY6's **check-only** empty-list form lands: a
//! `let xs: List<…> = []` types the empty literal *against* its annotation
//! rather than synthesizing it (synthesis fires E0713 — nothing to infer the
//! element type or size bound from). The annotation read here is the same
//! `TypeRef → Ty` lift the signature pass runs, so a `let` annotation reads
//! identically to a parameter or return type.

use ck_hir::{ExprId, ExprKind, StmtKind};
use ck_span::Span;
use ck_syntax::{LetStmt, SyntaxKind};

use crate::check::Walker;
use crate::lift::lift_required_type_ref;
use crate::{Ty, assignable};

impl Walker<'_> {
    /// Type a `{ … }` block: walk each statement for its side effects on the
    /// local table, then type the block to its tail expression's type (or
    /// `Unit` for a tail-less block). Synthesis-only: the tail synths from its
    /// own text, with no expected-type pulled inward from the surrounding
    /// context.
    pub(crate) fn synth_block(&mut self, stmts: &[ck_hir::Stmt], tail: Option<ExprId>) -> Ty {
        // TY7 flow narrowing: a successful `Assert::guard(p)` narrows the locals
        // `p` constrains for the rest of *this* block (and its tail). The
        // narrowing is layered — each delta saves the local's prior table entry
        // and is unwound at block end, so references after the guard read the
        // narrowed type while the local's declared type is restored on exit
        // (`docs/impl/type-system/TY7-exhaustive-match-and-narrowing.md`).
        let mut saved: Vec<(ck_hir::LocalId, Option<Ty>)> = Vec::new();
        // TY7 dead-code sweep: once the actor's stack provably terminates before
        // a statement runs, that statement (and the block's tail) is unreachable
        // — **E0720**. The branch terminates when a statement's expression
        // synthesizes to `Nothing` (a future `Panic::raise`, an empty `match`),
        // or when an `Assert::guard` narrows a local to `Nothing` — its
        // predicate is then unsatisfiable, so its continuation cannot run (the
        // locked negative-residual rule in
        // `docs/impl/type-system/TY7-exhaustive-match-and-narrowing.md`).
        // `Nothing` is `assignable` to anything, so no type mismatch competes;
        // E0720 is the only signal. The dead statement is still synthesized (the
        // side-table stays total) before the diagnostic fires.
        let mut terminated = false;
        for stmt in stmts {
            if terminated {
                self.diagnostics
                    .push(crate::diag::e0720_dead_stmt(stmt.span));
            }
            match &stmt.kind {
                StmtKind::Let { binder, value } => {
                    let value_ty = self.synth_let_stmt(*binder, *value, stmt.span);
                    if matches!(value_ty, Ty::Nothing) {
                        terminated = true;
                    }
                }
                StmtKind::Return(value) => {
                    // TY8: a `return expr;` checks its value against the
                    // enclosing fn's declared surface (E0722 / E0723) and
                    // terminates the branch — control leaves, so every later
                    // statement and the tail are dead (E0720 above / below).
                    self.check_return_stmt(*value, stmt.span);
                    terminated = true;
                }
                StmtKind::Expr(id) => {
                    if self.walk_expr_stmt(*id, &mut saved) {
                        terminated = true;
                    }
                }
            }
        }
        if terminated && let Some(t) = tail {
            self.diagnostics
                .push(crate::diag::e0720_dead_stmt(self.body.expr(t).span));
        }
        // A block whose control flow provably diverges before the tail (a
        // `return` / `Panic::raise` / empty `match` / unsatisfiable guard) yields
        // no value — its type is `Nothing`, the stack-termination marker, so a
        // `fn f() -> Int { return n; }` body is `assignable` to its surface
        // rather than tripping a spurious E0722. The dead tail is still synth'd
        // for side-table totality.
        let result = if terminated {
            tail.map(|t| self.synth(t));
            Ty::Nothing
        } else {
            tail.map_or(Ty::Unit, |t| self.synth(t))
        };
        // Unwind the narrowings in reverse so the local table holds each
        // binder's declared type again outside this block.
        for (local, prior) in saved.into_iter().rev() {
            match prior {
                Some(ty) => {
                    self.results.locals.insert(local, ty);
                }
                None => {
                    self.results.locals.remove(&local);
                }
            }
        }
        result
    }

    /// Walk one `<expr>;` statement: synthesize it, then — if it is an
    /// `Assert::guard(p)` — apply `p`'s narrowing to every later statement and
    /// the tail, recording each prior local-table entry in `saved` for the
    /// block-end unwind. Returns whether the statement terminated the branch:
    /// the statement synthesized to `Nothing` (a `Panic::raise`, an empty
    /// `match`), or a guard narrowed a local to `Nothing` (its predicate is
    /// unsatisfiable, so its continuation is dead — the locked negative-residual
    /// rule in TY7).
    fn walk_expr_stmt(
        &mut self,
        id: ExprId,
        saved: &mut Vec<(ck_hir::LocalId, Option<Ty>)>,
    ) -> bool {
        let mut terminated = matches!(self.synth(id), Ty::Nothing);
        if let Some(pred) = crate::narrow::assert_guard_arg(self, id) {
            for (local, ty) in crate::narrow::guard_narrowing(self, pred) {
                if matches!(ty, Ty::Nothing) {
                    terminated = true;
                }
                saved.push((local, self.results.locals.get(&local).cloned()));
                self.results.locals.insert(local, ty);
            }
        }
        terminated
    }

    /// Check a `return <value>?;` against the enclosing fn's declared surface
    /// (TY8). A bare `return;` returns `Unit` (the `-> Unit` shorthand). The
    /// surface-membership / caller-must-consume routing is the same
    /// [`crate::diag::return_mismatch`] the body's trailing expression uses, so
    /// an explicit `return` and the implicit tail diagnose identically (E0722 /
    /// E0723). The returned value's `ExprId` is synth'd for side-table totality.
    fn check_return_stmt(&mut self, value: Option<ExprId>, stmt_span: Span) {
        let (synth, primary) = match value {
            Some(e) => (self.synth(e), self.body.expr(e).span),
            None => (Ty::Unit, stmt_span),
        };
        let surface = self.return_ty.clone();
        if !assignable(&synth, &surface) {
            self.diagnostics.push(crate::diag::return_mismatch(
                &synth,
                &surface,
                primary,
                self.return_ty_span,
                self.interner,
            ));
        }
    }

    /// Type a single `let [binder]: T? = value` statement and return the
    /// **value's** synthesized type (the block walk uses it to detect a
    /// `Nothing`-typed statement for the dead-code sweep). The annotation lift
    /// lands here — TY2's lazy-vs-eager rule (the locked entry in
    /// `docs/impl/type-system/TY2-synthesis-core.md#whats-open`) says fn / const
    /// / op are eager; everything else, lazy.
    fn synth_let_stmt(
        &mut self,
        binder: Option<ck_hir::LocalId>,
        value: ExprId,
        let_span: Span,
    ) -> Ty {
        let annotation = self.let_annotation(let_span);
        let Some(ann) = annotation else {
            let synth = self.synth(value);
            if let Some(id) = binder {
                self.results.locals.insert(id, synth.clone());
            }
            return synth;
        };
        // The annotation is the manifest slot a **check-only form** needs: an
        // empty list literal `[]` types *against* `ann` (TY6 Goal 2) rather than
        // synthesizing — synthesis would fire E0713 ("nothing to infer the
        // element/bound from"), but a `let xs: List<…> = []` is exactly the
        // annotated slot that supplies them. The node still needs its total
        // side-table entry, recorded directly via `record_type`.
        let is_empty_list = matches!(
            &self.body.expr(value).kind,
            ExprKind::List { elements } if elements.is_empty()
        );
        let value_ty = if is_empty_list {
            self.record_type(value, ann.clone());
            ann.clone()
        } else {
            // Synth then tie. The synth side-table records what was *typed*; the
            // local binder takes the user's *annotated* type so downstream
            // references read the stated intent. A mismatch here stays silent in
            // TY2 (no code assigned yet — TY2 "what's open").
            let synth = self.synth(value);
            let _ = assignable(&synth, &ann);
            synth
        };
        if let Some(id) = binder {
            self.results.locals.insert(id, ann);
        }
        value_ty
    }

    /// Read the optional `: T` annotation off a `let` statement by going back
    /// to the CST and lifting its [`TypeRef`](ck_syntax::TypeRef). The body's
    /// `Stmt.span` matches the parser's `LetStmt` node span (lowering preserves
    /// it), so a span-keyed search through the body CST finds the node; the
    /// annotation lift reuses the signature-pass machinery, so a `let`
    /// annotation reads identically to a parameter or return-type annotation
    /// (including generic-binder `Ty::Var` resolution via `caller_generics`).
    ///
    /// **Lazy lift.** The spec's locked "non-fn lifts are lazy" branch: a `let`
    /// annotation only matters when one is present, so the walk pays the CST
    /// lookup only for the `let`s that carry one. Returns `None` for a bare
    /// `let x = e` (or a malformed body with no CST).
    fn let_annotation(&mut self, let_span: Span) -> Option<Ty> {
        let root = self.body_cst?;
        let node =
            crate::value_turbofish::find_node_with_span(root, let_span, SyntaxKind::LetStmt)?;
        let tref = LetStmt::from_node(node)?.ty()?;
        Some(lift_required_type_ref(
            tref,
            self.src,
            self.scope,
            self.interner,
            self.caller_generics,
        ))
    }
}
