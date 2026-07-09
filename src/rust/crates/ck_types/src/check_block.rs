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

use ck_hir::{ExprId, ExprKind, Lit, LocalId, PatternKind, StmtKind};
use ck_span::Span;
use ck_syntax::{LetStmt, SyntaxKind, TrapStmt, TypeRef, child_nodes};

use crate::check::Walker;
use crate::check_util::ERROR_NAME;
use crate::lift::{lift_required_type_ref, single_type_head_name};
use crate::value_turbofish::find_node_with_span;
use crate::{ExistentialKind, Primitive, Ty, assignable};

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
                StmtKind::Let { pattern, value } => {
                    let value_ty = self.synth_let_stmt(pattern, *value, stmt.span);
                    if matches!(value_ty, Ty::Nothing) {
                        terminated = true;
                    }
                }
                // TY8: a `return expr;` checks against the declared surface
                // (E0722/E0723) and terminates the branch (E0720 above/below).
                StmtKind::Return(value) => {
                    self.check_return_stmt(*value, stmt.span);
                    terminated = true;
                }
                StmtKind::Expr(id) => {
                    if self.walk_expr_stmt(*id, &mut saved) {
                        terminated = true;
                    }
                }
                StmtKind::Trap { binder, body } => self.synth_trap_stmt(*binder, *body, stmt.span),
                // A `defer` expr is synth'd for totality; it runs at scope
                // exit, so it never terminates the branch here (TY8/LC10).
                StmtKind::Defer(expr) => drop(self.synth(*expr)),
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

    /// Type a `trap (pat) { body }` statement: bind the error local to its
    /// declared payload type, then type the handler body. The payload type is
    /// re-read off the CST (manifest-read discipline); a binder-less `trap(_)`
    /// catch-all skips the binding, and an anonymous `trap(e)` with no `: Type`
    /// fires **E0725**.
    fn synth_trap_stmt(&mut self, binder: Option<LocalId>, body: ExprId, trap_span: Span) {
        if let Some(ty) = self.trap_binder_type(trap_span)
            && let Some(local) = binder
        {
            self.results.locals.insert(local, ty);
        }
        self.synth(body);
    }

    /// Resolve the declared payload type of a trap binder, reading it off the
    /// CST at `trap_span`. A `trap(e: T)` lifts `T` (a concrete error or an
    /// `or`-union); the wildcard `trap(e: _)` and the named `trap(e: Error)`
    /// both bind the closed [`Error`](ExistentialKind::Error) existential; a
    /// binder-less `trap(_)` catches every error and binds nothing (`None`, no
    /// diagnostic); an anonymous `trap(e)` (a binder with no `: Type`) is the
    /// forbidden form — **E0725**, `None`.
    fn trap_binder_type(&mut self, trap_span: Span) -> Option<Ty> {
        let root = self.body_cst?;
        let node = find_node_with_span(root, trap_span, SyntaxKind::TrapStmt)?;
        let pat = TrapStmt::from_node(node)?.pattern()?;
        match pat.kind {
            // `trap(_)` — catch-all, binds nothing.
            SyntaxKind::WildcardPattern => None,
            // `trap(e: T)` / `trap(e: _)` / `trap(e: Error)`. The wildcard `_`
            // is a `WildcardType` child (never a liftable `TypeRef`); it and the
            // named `Error` both bind the closed existential.
            SyntaxKind::TypeAssertPattern => {
                if child_nodes(pat).any(|n| n.kind == SyntaxKind::WildcardType) {
                    return Some(Ty::Existential(ExistentialKind::Error));
                }
                let tref = child_nodes(pat).find_map(TypeRef::from_node)?;
                if single_type_head_name(tref, self.src) == Some(ERROR_NAME) {
                    return Some(Ty::Existential(ExistentialKind::Error));
                }
                Some(lift_required_type_ref(
                    tref,
                    self.src,
                    self.scope,
                    self.interner,
                    self.caller_generics,
                ))
            }
            // `trap(e)` and any other non-type binder — anonymous trap.
            _ => {
                self.diagnostics.push(crate::diag::e0725(pat.span));
                None
            }
        }
    }

    /// Type a single `let <pattern>: T? = value` statement and return the
    /// **value's** synthesized type (the block walk uses it to detect a
    /// `Nothing`-typed statement for the dead-code sweep). The annotation lift
    /// lands here — TY2's lazy-vs-eager rule (the locked entry in
    /// `docs/impl/type-system/TY2-synthesis-core.md#whats-open`) says fn / const
    /// / op are eager; everything else, lazy.
    ///
    /// Destructuring is a **language primitive** (R2c-fe): `pattern` is the same
    /// [`ck_hir::Pattern`] a match arm binds. A simple [`PatternKind::Binder`] /
    /// `_` takes the declared-or-synthesized type directly; a destructure
    /// (`Point { x, y }`, `[a, b]`, `[a, ..rest]`) is routed to
    /// [`crate::let_pattern::check_let_pattern`], which checks irrefutability
    /// (E0731) and flows each binder's type from the value's type.
    fn synth_let_stmt(&mut self, pattern: &ck_hir::Pattern, value: ExprId, let_span: Span) -> Ty {
        let annotation = self.let_annotation(let_span);
        // An annotation is a MANIFEST PIN for the initializer (plan_values §4;
        // owner 2026-07-09 — the annotation is a DEFINITION, the turbofish `::<T>`
        // a conversion): where a literal consults an expected type, the written
        // type IS the initializer's type. This is the ONE pin channel, not
        // checking-mode inference — it fires only at the direct initializer
        // literal (never into a sub-expression) and only for a literal that admits
        // the annotation ([`Self::initializer_pins_to`]): the empty list `[]`
        // (synthesis alone fires E0713 — nothing to infer the element type / bound
        // from, TY6 Goal 2) and a scalar literal (numeric / char / bool, which
        // otherwise takes its default, e.g. `1 : Int`). Every other initializer —
        // a composite construction under an annotation included — rides the
        // ordinary synth-then-tie path unchanged. The pinned node takes its total
        // side-table entry via `record_type` (recorded directly, so the empty list
        // never fires E0713 and a scalar literal never records its default first).
        let value_ty = if let Some(ann) = &annotation
            && self.initializer_pins_to(value, ann)
        {
            self.record_type(value, ann.clone());
            // The pinned literal is not synth-walked (its type comes straight from
            // the annotation), so its one domain check — the `bit` {0, 1} gate
            // (B5) — must fire here, on the annotated-definition surface.
            let value_span = self.body.expr(value).span;
            self.check_bit_literal_domain(ann, value_span);
            ann.clone()
        } else {
            let synth = self.synth(value);
            if let Some(ann) = &annotation {
                // Synth then tie: a mismatch here stays silent in TY2 (no code
                // assigned yet — TY2 "what's open").
                let _ = assignable(&synth, ann);
            }
            synth
        };
        // The type a binder takes: the user's *annotated* intent when present, the
        // synthesized value type otherwise. This is also the scrutinee a
        // destructure is checked against.
        let bind_ty = annotation.unwrap_or_else(|| value_ty.clone());
        match &pattern.kind {
            PatternKind::Binder(local) => {
                self.results.locals.insert(*local, bind_ty);
            }
            // `let _ = e;` binds nothing and is trivially irrefutable.
            PatternKind::Wildcard => {}
            // `let x: T = e;` — the annotated simple-binder form. The `: T` parses
            // as a `TypeAssert` wrapping the identifier, so it *is* the annotation
            // (already lifted into `bind_ty` via `LetStmt::ty`), not a runtime type
            // test: it is irrefutable, and the inner binder takes the asserted
            // type. A binder-less `TypeAssert` (a non-identifier inner, not
            // representable further in this HIR) binds nothing.
            PatternKind::TypeAssert { binder } => {
                if let Some(local) = binder {
                    self.results.locals.insert(*local, bind_ty);
                }
            }
            // A destructure — records irrefutability (E0731) and flows binder
            // types from the value's type.
            _ => crate::let_pattern::check_let_pattern(self, pattern, &bind_ty),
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

    /// Whether the `let` initializer at `value` is a **literal that consults the
    /// annotation as its manifest pin** — the one channel a written type feeds an
    /// initializer's type (`plan_values` §4), covering the empty list and the scalar
    /// literals through a single predicate (no per-shape Let-level fork). It is
    /// `true` for:
    ///
    /// - an **empty list** `[]` (any annotation) — synthesis alone fires E0713
    ///   (nothing to infer the element type / size bound from), so the annotation
    ///   is mandatory (the TY6 Goal-2 form); the annotation supplies the whole
    ///   `List<…>` type.
    /// - a **scalar literal** (numeric / char / bool) whose kind admits the
    ///   annotation's scalar family — `let x: u8 = 1` ≡ `let x = 1::<u8>` (B4b), so
    ///   the literal lowers as a genuine narrow / char / bool const at its real
    ///   width. Membership lives on [`Primitive`] ([`Primitive::accepts_int_literal`]
    ///   / [`Primitive::is_float`] / `Char` / `Bool`), never a `match "u8"`
    ///   per-name arm; a `String` literal is a composite (Phase C), never a scalar
    ///   pin.
    ///
    /// Everything else — a non-empty list, a record / union construction, a local
    /// reference (`let x: u8 = someIntLocal` is an honest error, NOT a silent
    /// conversion) — returns `false` and falls through to synth-then-tie. This is a
    /// manifest pin, NOT checking-mode inference: only the direct initializer node
    /// is consulted, never an inner sub-expression.
    fn initializer_pins_to(&self, value: ExprId, ann: &Ty) -> bool {
        match &self.body.expr(value).kind {
            ExprKind::List { elements } => elements.is_empty(),
            ExprKind::Lit(lit) => {
                let Ty::Primitive(p) = ann else {
                    return false;
                };
                match lit {
                    Lit::Int => p.accepts_int_literal(),
                    Lit::Float => p.is_float(),
                    Lit::Char => matches!(p, Primitive::Char),
                    Lit::Bool => matches!(p, Primitive::Bool),
                    // `String` is a composite value type, not a scalar pin (Phase C).
                    Lit::Str => false,
                }
            }
            _ => false,
        }
    }

    /// The `bit` type's `{0, 1}` domain check (B5) — the one genuinely
    /// bit-specific piece of the slice. A `bit` is a distinct scalar value type
    /// inhabited only by `0` and `1`; an int literal pinned to `bit` — by
    /// annotation (`let i: bit = 5`) or turbofish (`2::<bit>`, checked at the
    /// numeric-literal site) — whose value is outside `{0, 1}` is a compile-time
    /// error (E0740), enforcing the type's domain at check time (`plan_values` §4:
    /// an invalid literal is a compile error, not a runtime raise). A no-op for
    /// every other type: the pin machinery stays generic, and only this domain
    /// gate names `bit`. Shared by both pin surfaces
    /// ([`crate::check_lit`]'s numeric-literal reader calls it for the turbofish).
    pub(crate) fn check_bit_literal_domain(&mut self, ty: &Ty, lit_span: Span) {
        if !matches!(ty, Ty::Primitive(Primitive::Bit)) {
            return;
        }
        let text = self
            .src
            .get(lit_span.start.to_usize()..lit_span.end.to_usize())
            .unwrap_or("");
        // A pinned literal's span may cover its `::<bit>` turbofish — the value is
        // everything before the `::` (mirrors the lowering literal reader).
        let value = text.split("::").next().unwrap_or(text).trim();
        if !matches!(value.parse::<i64>(), Ok(0 | 1)) {
            self.diagnostics.push(crate::diag::e0740(value, lit_span));
        }
    }
}
