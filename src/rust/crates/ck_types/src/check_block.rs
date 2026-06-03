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
        for stmt in stmts {
            match &stmt.kind {
                StmtKind::Let { binder, value } => {
                    // `let x: T = e` lands its annotation lift here — TY2's
                    // lazy-vs-eager rule (the locked entry in
                    // `docs/impl/type-system/TY2-synthesis-core.md#whats-open`)
                    // says fn / const / op are eager; everything else, lazy.
                    let annotation = self.let_annotation(stmt.span);
                    if let Some(ann) = annotation {
                        // The annotation is the manifest slot a **check-only
                        // form** needs: an empty list literal `[]` types
                        // *against* `ann` (TY6 Goal 2) rather than synthesizing
                        // — synthesis would fire E0713 ("nothing to infer the
                        // element/bound from"), but a `let xs: List<…> = []` is
                        // exactly the annotated slot that supplies them. The
                        // node still needs its total side-table entry, recorded
                        // directly via `record_type`.
                        let is_empty_list = matches!(
                            &self.body.expr(*value).kind,
                            ExprKind::List { elements } if elements.is_empty()
                        );
                        if is_empty_list {
                            self.record_type(*value, ann.clone());
                        } else {
                            // Synth then tie. The synth side-table records what
                            // was *typed*; the local binder takes the user's
                            // *annotated* type so downstream references read the
                            // stated intent. A mismatch here stays silent in TY2
                            // (no code assigned yet — TY2 "what's open").
                            let synth = self.synth(*value);
                            let _ = assignable(&synth, &ann);
                        }
                        if let Some(id) = binder {
                            self.results.locals.insert(*id, ann);
                        }
                    } else {
                        let synth = self.synth(*value);
                        if let Some(id) = binder {
                            self.results.locals.insert(*id, synth);
                        }
                    }
                }
                StmtKind::Expr(id) => {
                    self.synth(*id);
                    // After typing an `Assert::guard(p)` statement, apply `p`'s
                    // narrowing to every later statement and the tail.
                    if let Some(pred) = crate::narrow::assert_guard_arg(self, *id) {
                        for (local, ty) in crate::narrow::guard_narrowing(self, pred) {
                            saved.push((local, self.results.locals.get(&local).cloned()));
                            self.results.locals.insert(local, ty);
                        }
                    }
                }
            }
        }
        let result = tail.map_or(Ty::Unit, |t| self.synth(t));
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
        let node = crate::value_turbofish::find_node_with_span(root, let_span, SyntaxKind::LetStmt)?;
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
