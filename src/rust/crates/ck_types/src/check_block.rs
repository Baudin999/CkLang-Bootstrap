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

use ck_hir::{ExprId, ExprKind, LocalId, Pattern, PatternKind, StmtKind};
use ck_span::Span;
use ck_syntax::{LetStmt, SyntaxKind, TrapStmt, TypeRef, child_nodes};

use crate::check::Walker;
use crate::check_util::ERROR_NAME;
use crate::lift::{lift_required_type_ref, single_type_head_name};
use crate::value_turbofish::find_node_with_span;
use crate::{ExistentialKind, Ty, assignable};

/// The single [`LocalId`] a `let mut` pattern binds, when it is a bare binder
/// (`let mut x`) or a type-asserted one (`let mut x: Int`) — the two irrefutable
/// forms a mutable local takes this slice. A wildcard, a destructure, or a
/// parser-recovered pattern binds no single mutable local, so it contributes
/// nothing to the `with mut`-target set (a mutable destructure is a later slice).
fn mut_binder_local(pattern: &Pattern) -> Option<LocalId> {
    match pattern.kind {
        PatternKind::Binder(local) => Some(local),
        PatternKind::TypeAssert { binder } => binder,
        _ => None,
    }
}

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
        // TY7 dead-code sweep: once the stack provably terminates before a
        // statement runs, that statement (and the tail) is unreachable — **E0720**.
        // The branch terminates when a statement synthesizes to `Nothing` (a
        // `Panic::raise`, an empty `match`) or an `Assert::guard` narrows a local
        // to `Nothing` (the locked negative-residual rule,
        // `docs/impl/type-system/TY7-exhaustive-match-and-narrowing.md`). The dead
        // statement is still synthesized (the side-table stays total) first.
        let mut terminated = false;
        for stmt in stmts {
            if terminated {
                self.diagnostics
                    .push(crate::diag::e0720_dead_stmt(stmt.span));
            }
            match &stmt.kind {
                StmtKind::Let {
                    pattern,
                    value,
                    mutable,
                } => {
                    let value_ty = self.synth_let_stmt(pattern, *value, *mutable, stmt.span);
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
    fn synth_let_stmt(
        &mut self,
        pattern: &ck_hir::Pattern,
        value: ExprId,
        mutable: bool,
        let_span: Span,
    ) -> Ty {
        // A `let mut x = e` binder joins the `with mut`-target set
        // (`docs/syntax.md` · "Mutation"): a later `with mut x` is then admitted
        // rather than E0746. Single-binding discipline this slice — only a bare
        // or type-asserted binder contributes (a mutable destructure is a later
        // slice).
        if mutable && let Some(local) = mut_binder_local(pattern) {
            self.results.mut_locals.insert(local);
        }
        let slot = self.let_annotation(let_span);
        let annotation = slot.as_ref().map(|(ty, _)| ty.clone());
        // The initializer SELF-TYPES (`plan_values_02.md` §1.1): the annotation
        // is the type of the slot, never of the value — nothing retypes a
        // literal, and the binding's coercion into the slot is lowering's one
        // `coerce` (§1.3–§1.5), not a checker pin. The ONE exception that is
        // not a pin: the empty former `[]` is `List.Empty<T>` with a genuinely
        // OPEN generic — synthesis alone has nothing to resolve `T` from
        // (E0713), so a `let` annotation resolves it, the same §1b resolution
        // the turbofish surfaces perform (§2a — "none of these reopen the
        // deleted pin channel"). No self-type exists to override there.
        let value_ty = if let Some(ann) = &annotation
            && empty_list_former(self.body.expr(value))
        {
            self.record_type(value, ann.clone());
            ann.clone()
        } else {
            let synth = self.synth(value);
            self.coerce_into_slot(value, &synth, slot.as_ref());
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

    /// Apply the **assignment coercion** of `plan_values_02.md` §1.3 to a `let`
    /// initializer: "`let x: T = e` coerces `e`'s value into the `T` slot. This
    /// is the *same* operation as the coercion turbofish `e::T` — one coercion,
    /// two surfaces." So the annotation is emphatically NOT tied against the
    /// initializer's self-type: `let s: String = "hi"` is a legal coercion of a
    /// `String<2>` value into a `String<64>` slot, exactly as `"hi"::String` is,
    /// and a bound is not an equality obligation at this site (that is the **`fn`**
    /// boundary — §1a, strict in / strict out, E0702 / E0722 — which coerces
    /// nothing in either direction; do not unify the two).
    ///
    /// The container clause is fit-gated on the **exact §2 measure**, never the
    /// literal's `2^k` bucket: `[1, 2, 3]` measures 3, so it coerces into a
    /// `List<Int, 3>` slot even though it self-types `List<Int, 4>`. The one
    /// failure is **over-measure** — element-dropping has no machine operation —
    /// and it is **E0715**, the same code the turbofish surface raises for the
    /// same reason, from the same law
    /// ([`crate::coerce::over_measured_bound`]).
    ///
    /// A non-literal initializer — a local, a call result, a `++` — the checker
    /// cannot read, so it has no *literal* measure. It is **not ungated**: the
    /// measure the compiler has for it is the value's own declared bound
    /// ([`crate::coerce::declared_measure`]), the largest content it could
    /// carry, and reading that as the measure is conservative in the only
    /// direction that is safe — a widening still fits (`String<64>` into
    /// `String<128>`), and a narrowing the compiler cannot prove is refused
    /// rather than assumed. The bound is the capacity every later stage reserves
    /// from and `len ≤ size` is the invariant `tests/corpus/stdlib/Types.ck`
    /// states on the declaration line, so taking a narrower annotation verbatim
    /// would assert a number the compiler never computed — Law 1 read backwards.
    ///
    /// That is the SAME measure [`crate::coerce::coerce_container_into`] hands
    /// the turbofish surface, which is the point: §1.3 says the two surfaces are
    /// one operation, so they read one law out of one module. There is no second
    /// law here, only the second surface calling it — the composition itself is
    /// [`crate::coerce::slot_measure`], so "which measure does a slot gate on"
    /// is answered in the clause's own home rather than in this walk.
    ///
    /// Three more clauses, owner rulings 2026-09-29, each the SAME function the
    /// `::` surface calls, so the two spellings accept and refuse alike:
    ///
    /// - a value the compiler KNOWS must fit a scalar slot
    ///   ([`crate::coerce::refuse_unfit_known`], **E0764**): `let x: u8 = 258`
    ///   is refused, never 2. A runtime value narrows as before (§1.5).
    /// - a list literal coerces element by element
    ///   ([`crate::coerce::coerce_list_literal`]), so `let xs: List<byte, 4> =
    ///   [1, 2, 3, 4]` is legal and `[258, 1]` in a `List<byte, 2>` slot is not.
    /// - any other list whose element type differs from the slot's has no
    ///   operation (**E0765**): an `Int` buffer read at a `byte` stride is a
    ///   wrong answer, not a coercion.
    ///
    /// Before all of them, a value of another scalar class has no operation
    /// into the slot at all ([`crate::scalar::crosses_class`], **E0702**, the
    /// code a wrong-typed argument or record field gets): `let x: Int = "hi"`,
    /// `let b: Bool = 1` and `let s: String = 7` are refused at check, where
    /// they used to reach codegen. Each record type is a class of its own, so
    /// `let a: RecordA = make_b()` is refused too.
    fn coerce_into_slot(&mut self, value: ExprId, synth: &Ty, slot: Option<&(Ty, Span)>) {
        let Some((ann, ann_span)) = slot else { return };
        if matches!(synth, Ty::Unknown) {
            return; // already refused where it was synthesized
        }
        let span = self.body.expr(value).span;
        if !assignable(synth, ann) && crate::scalar::crosses_class(synth, ann, self.interner) {
            self.diagnostics.push(crate::diag::e0702(
                synth,
                ann,
                span,
                *ann_span,
                self.interner,
            ));
            return;
        }
        if let Some(known) = self.known_int(value) {
            crate::coerce::refuse_unfit_known(
                i128::from(known),
                ann,
                span,
                self.interner,
                self.diagnostics,
            );
            return;
        }
        if let ExprKind::List { elements } = &self.body.expr(value).kind
            && crate::coerce::element_ty(ann).is_some()
        {
            let facts = self.literal_elements(elements);
            crate::coerce::coerce_list_literal(&facts, ann, span, self.interner, self.diagnostics);
            return;
        }
        if crate::coerce::element_mismatch(synth, ann) {
            self.diagnostics
                .push(crate::diag::e0765(synth, ann, span, self.interner));
            return;
        }
        let Some(measure) = crate::coerce::slot_measure(self.literal_measure(value), synth) else {
            return;
        };
        if let Some(bound) = crate::coerce::over_measured_bound(synth, measure, ann) {
            self.diagnostics.push(crate::diag::e0715(
                usize::try_from(measure).unwrap_or(usize::MAX),
                bound,
                self.body.expr(value).span,
            ));
        }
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
    fn let_annotation(&mut self, let_span: Span) -> Option<(Ty, Span)> {
        let root = self.body_cst?;
        let node =
            crate::value_turbofish::find_node_with_span(root, let_span, SyntaxKind::LetStmt)?;
        let tref = LetStmt::from_node(node)?.ty()?;
        let ty = lift_required_type_ref(
            tref,
            self.src,
            self.scope,
            self.interner,
            self.caller_generics,
        );
        Some((ty, tref.node().span))
    }
}

/// Whether a `let` initializer is the **empty former `[]`** — `List.Empty<T>`
/// with an open `T` that only a slot can resolve (`plan_values_02.md` §2a).
/// Only the direct initializer node is consulted, never a sub-expression, and
/// only the empty former qualifies: every complete value (a scalar literal
/// included) self-types on its own (§1.1) and reaches its slot through
/// lowering's one coercion, never a checker retype.
pub(crate) fn empty_list_former(expr: &ck_hir::Expr) -> bool {
    matches!(&expr.kind, ExprKind::List { elements } if elements.is_empty())
}
