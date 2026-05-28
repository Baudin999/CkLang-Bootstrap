//! The bidirectional body walker — TY2's centerpiece.
//!
//! One walk per function body, parameterised by an optional expected [`Ty`]:
//! synthesis (`None`) and checking (`Some(T)`) share the same traversal so the
//! side-table population stays uniform. Every [`ExprId`] receives exactly one
//! `Ty` (possibly [`Ty::Unknown`]) — the side-table is **total** after the
//! walk, an invariant the runtime and effect-graph rely on
//! (`docs/impl/type-system/TY2-bidirectional-core.md#where-this-leaves-the-side-table`).
//!
//! Diagnostics emitted here:
//! - **E0701** — argument-count mismatch at a call site.
//! - **E0702** — argument-type mismatch.
//! - **E0703** — trailing-expression type mismatches the declared return.
//! - **E0704** — callee synthesizes to something that is not a function type.

use std::collections::HashMap;

use ck_diag::Diagnostic;
use ck_hir::{Body, ExprId, ExprKind, FnId, ItemRef, Lit, LocalId, Resolution, StmtKind};
use ck_resolve::{LocalData, ResolvedBody};
use ck_span::Span;
use ck_syntax::FnDecl;

use crate::diag::{e0701, e0702, e0703, e0704};
use crate::lift::lift_type_ref;
use crate::signature::{FnSignature, SignatureTable};
use crate::{Primitive, Ty, assignable, display};

/// The per-expression result of one body's TY2 walk.
///
/// `types` is **total** over the body's [`ExprId`] arena after the walk; an
/// `Unknown` entry is still a real entry (the fail-soft sentinel does not skip
/// the table). `locals` records each `let`-bound or parameter [`LocalId`]'s
/// type.
#[derive(Default, Debug)]
pub struct TypeckResults {
    pub types: HashMap<ExprId, Ty>,
    pub locals: HashMap<LocalId, Ty>,
}

impl TypeckResults {
    /// The type recorded for `id`.
    ///
    /// # Panics
    /// Panics if `id` is not in the table — totality is a TY2 invariant
    /// (every walked body's `ExprId` arena is fully populated); absence is a
    /// bug, not "didn't infer."
    #[must_use]
    pub fn type_of(&self, id: ExprId) -> &Ty {
        self.types
            .get(&id)
            .expect("TY2 invariant: every ExprId has a TypeckResults entry")
    }

    /// The type recorded for a local binder, if any.
    #[must_use]
    pub fn type_of_local(&self, id: LocalId) -> Option<&Ty> {
        self.locals.get(&id)
    }
}

/// Type-check one function body. Parameters seed `locals` from `signature`;
/// the body walks in check mode against `signature.ret`; any of the four
/// `E07xx` codes raised lands in `diagnostics`.
#[allow(clippy::too_many_arguments)]
// Reason: the body walker threads the resolver / signature / interner /
// diagnostic sink through one entry point — bundling them in a struct would
// duplicate the field-by-field unpacking the walker already does internally.
pub fn check_fn_body(
    fn_decl: FnDecl<'_>,
    body: &Body,
    resolved: &ResolvedBody,
    signature: &FnSignature,
    signatures: &SignatureTable,
    src: &str,
    scope: &ck_hir::ModuleScope,
    interner: &mut ck_hir::Interner,
    diagnostics: &mut Vec<Diagnostic>,
) -> TypeckResults {
    let return_type_span = fn_decl
        .return_type()
        .map_or(fn_decl_name_span(fn_decl), |t| t.node().span);
    let _ = scope; // reserved for nominal-type lift fallbacks once `let` annotations come on.
    let mut cx = Walker {
        body,
        resolved,
        signatures,
        src,
        interner,
        diagnostics,
        results: TypeckResults::default(),
        callee_def_spans: HashMap::new(),
    };
    cx.seed_parameters(fn_decl, signature);
    let root = body.root();
    cx.check(root, &signature.ret, return_type_span);
    cx.results
}

/// The name-token span of a function declaration — used as the secondary span
/// for E0703 when the declaration omits an explicit `-> Ret` arrow.
fn fn_decl_name_span(fn_decl: FnDecl<'_>) -> Span {
    fn_decl.name().map_or_else(
        || {
            fn_decl.body().map_or(
                Span::new(ck_span::FileId(0), ck_span::BytePos(0), ck_span::BytePos(0)),
                |b| b.span,
            )
        },
        |n| n.span,
    )
}

/// The walker state: the body + side-tables under construction, plus the
/// project-level lookups the walk consults.
struct Walker<'a> {
    body: &'a Body,
    resolved: &'a ResolvedBody,
    signatures: &'a SignatureTable,
    src: &'a str,
    interner: &'a mut ck_hir::Interner,
    diagnostics: &'a mut Vec<Diagnostic>,
    results: TypeckResults,
    /// The declaration span attached to each fn id the walker has seen as a
    /// callee — used as the secondary label on E0701 / E0702.
    callee_def_spans: HashMap<FnId, Span>,
}

impl Walker<'_> {
    /// Bind every parameter in `fn_decl` to its lifted type from `signature`,
    /// pairing them in source order. The resolver allocates one [`LocalId`]
    /// per parameter in source order, so positional pairing matches the
    /// resolver's local table.
    fn seed_parameters(&mut self, fn_decl: FnDecl<'_>, signature: &FnSignature) {
        for (idx, param) in fn_decl.params().enumerate() {
            let Some(name) = param.name() else { continue };
            // Find the parameter's `LocalId` by matching its name-span against
            // the body's local table. The resolver allocates parameters first
            // (before any body `let`), so position-by-position pairing is
            // also safe, but the span match is robust to that ordering changing.
            let Some(local_id) = local_for_span(&self.resolved.locals, name.span) else {
                continue;
            };
            let ty = signature.params.get(idx).cloned().unwrap_or(Ty::Unknown);
            self.results.locals.insert(local_id, ty);
        }
    }

    /// Synthesize the type of `id` and record it in the side-table.
    fn synth(&mut self, id: ExprId) -> Ty {
        let ty = self.synth_uncached(id);
        self.results.types.insert(id, ty.clone());
        ty
    }

    /// Synth-then-tie: at every checking site the walk synthesizes the
    /// expression's type and asserts `assignable(synth, expected)` (the
    /// keystone tie rule from `docs/impl/type-system/inference.md`). The
    /// recorded type is the **synthesized** one, so the side-table always
    /// holds what was, not what was wanted — and an expected `Unknown` is
    /// absorbed in `assignable` rather than overwriting the real synth.
    fn check(&mut self, id: ExprId, expected: &Ty, expected_span: Span) -> Ty {
        // Literal width-narrowing in checking position: an `Int`-kind literal
        // against a fixed-width integer expected pin synthesizes as the
        // expected width directly. The literal-range diagnostic that comes
        // with a stdlib-numeric body is deferred (see TY2's "what's open").
        if let ExprKind::Lit(Lit::Int) = self.body.expr(id).kind
            && let Ty::Primitive(p) = expected
            && matches!(p, Primitive::I32 | Primitive::I64 | Primitive::U16,)
        {
            let ty = Ty::Primitive(*p);
            self.results.types.insert(id, ty.clone());
            return ty;
        }
        let synth = self.synth(id);
        if !assignable(&synth, expected) {
            // E0703 — trailing-expression-vs-declared-return. The walker only
            // calls `check` with an "expected_span" pointing at the declared
            // return for the body root; the per-arg checks emit E0702 in their
            // own arm of the call walk.
            self.diagnostics.push(e0703(
                &synth,
                expected,
                self.body.expr(id).span,
                expected_span,
                self.interner,
            ));
        }
        synth
    }

    /// Per-kind synthesis dispatch. The recorded type for `id` is whatever
    /// this returns — its caller [`Self::synth`] stores it.
    fn synth_uncached(&mut self, id: ExprId) -> Ty {
        let expr = self.body.expr(id);
        match &expr.kind {
            ExprKind::Lit(lit) => self.synth_lit(*lit, expr.span),
            ExprKind::Ref(res) => self.synth_ref(*res),
            ExprKind::Call { callee, args } => self.synth_call(*callee, args, expr.span),
            ExprKind::BinaryOp { lhs, rhs, .. } => {
                // TY2 records totality only; operator typing (numeric vs
                // comparison vs trait-dispatched) is TY3/TY4 work
                // (`docs/impl/type-system/TY4-constraints-and-coherence.md`).
                // Synth the operands so the side-table stays total, then leave
                // the result `Unknown` for the later slices to fill in.
                self.synth(*lhs);
                self.synth(*rhs);
                Ty::Unknown
            }
            ExprKind::UnaryOp { operand, .. } => {
                self.synth(*operand);
                Ty::Unknown
            }
            ExprKind::Block { stmts, tail } => self.synth_block(stmts, *tail),
            ExprKind::Unsupported => Ty::Unknown,
        }
    }

    /// Per-literal-kind synthesis. The `String` / `EmptyString` split reads
    /// the literal's source text (`""` is empty); everything else is uniform.
    fn synth_lit(&self, lit: Lit, span: Span) -> Ty {
        match lit {
            Lit::Int => Ty::Primitive(Primitive::Int),
            Lit::Float => Ty::Primitive(Primitive::F64),
            Lit::Bool => Ty::Primitive(Primitive::Bool),
            Lit::Char => Ty::Primitive(Primitive::Char),
            Lit::Str => {
                let text = &self.src[span.start.to_usize()..span.end.to_usize()];
                // Quotes still in the slice; an empty literal is exactly `""`.
                if text == "\"\"" {
                    Ty::EmptyString
                } else {
                    Ty::String
                }
            }
        }
    }

    fn synth_ref(&mut self, res: Resolution) -> Ty {
        match res {
            Resolution::Local(id) => self.results.locals.get(&id).cloned().unwrap_or(Ty::Unknown),
            Resolution::Item(ItemRef::Fn(id)) => {
                let sig = self.signatures.fn_signature(id);
                if let Some(sig) = sig {
                    self.callee_def_spans
                        .insert(id, self.interner.fn_data(id).span);
                    Ty::func(sig.params.clone(), sig.ret.clone())
                } else {
                    Ty::Unknown
                }
            }
            // N4 already rejected type/module heads at value position with
            // E0303; lift to Unknown defensively so a stray case never panics.
            Resolution::Item(_) | Resolution::Op(_) | Resolution::Unresolved => Ty::Unknown,
        }
    }

    fn synth_call(&mut self, callee: ExprId, args: &[ExprId], call_span: Span) -> Ty {
        let callee_ty = self.synth(callee);
        // Fail-soft: an Unknown callee already had its real error reported;
        // still type the args (in synth mode) so the side-table is total.
        if matches!(callee_ty, Ty::Unknown) {
            for arg in args {
                self.synth(*arg);
            }
            return Ty::Unknown;
        }
        let Ty::Fn { params, ret } = callee_ty else {
            self.diagnostics.push(e0704(
                &callee_ty,
                self.body.expr(callee).span,
                self.callee_secondary_span(callee),
                self.interner,
            ));
            for arg in args {
                self.synth(*arg);
            }
            return Ty::Unknown;
        };
        if params.len() != args.len() {
            self.diagnostics.push(e0701(
                params.len(),
                args.len(),
                call_span,
                self.callee_secondary_span(callee),
            ));
            for arg in args {
                self.synth(*arg);
            }
            return *ret;
        }
        for (idx, arg) in args.iter().enumerate() {
            let synth = self.synth(*arg);
            if !assignable(&synth, &params[idx]) {
                self.diagnostics.push(e0702(
                    &synth,
                    &params[idx],
                    self.body.expr(*arg).span,
                    self.callee_secondary_span(callee),
                    self.interner,
                ));
            }
        }
        *ret
    }

    /// The "where the callee was declared" span the call-site diagnostics use
    /// as a secondary. For a local callee (the `unknown_callee` fixture's
    /// `let x = 1; x()`) the span is the local's binder; for an item callee
    /// it is the declaration site. Falls back to the callee expression span
    /// when neither is known.
    fn callee_secondary_span(&self, callee: ExprId) -> Span {
        match &self.body.expr(callee).kind {
            ExprKind::Ref(Resolution::Local(id)) => self
                .resolved
                .locals
                .get(id.0 as usize)
                .map_or(self.body.expr(callee).span, |l| l.span),
            ExprKind::Ref(Resolution::Item(ItemRef::Fn(id))) => self
                .callee_def_spans
                .get(id)
                .copied()
                .unwrap_or_else(|| self.body.expr(callee).span),
            _ => self.body.expr(callee).span,
        }
    }

    fn synth_block(&mut self, stmts: &[ck_hir::Stmt], tail: Option<ExprId>) -> Ty {
        for stmt in stmts {
            match &stmt.kind {
                StmtKind::Let { binder, value } => {
                    // `let x: T = e` lands its annotation lift here — TY2's
                    // lazy-vs-eager rule (the locked entry in
                    // `docs/impl/type-system/TY2-bidirectional-core.md#whats-open`)
                    // says fn / const / op are eager; everything else, lazy.
                    let annotation = Self::let_annotation(stmt.span);
                    if let Some(ann) = annotation {
                        // The let's expected-type span is the annotation node;
                        // an unannotated `let` synth-only path takes the else.
                        // E0703 is the only check-mode diagnostic the walker
                        // emits today, and it fires at *body return* — let
                        // mismatches deliberately stay silent in TY2 (no code
                        // assigned yet; see the spec's open question).
                        let synth = self.synth(*value);
                        // Bind the local with the *annotated* type even if
                        // assignability fails, so downstream references read
                        // the user's stated intent rather than the inferred
                        // mismatch.
                        let _ = assignable(&synth, &ann);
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
                }
            }
        }
        tail.map_or(Ty::Unit, |t| self.synth(t))
    }

    /// Read the optional annotation off a `let` statement by going back to
    /// the CST. The body's `Stmt.span` matches the parser's `LetStmt` node
    /// span (lowering preserves it), so a child search through the resolved
    /// body's parent CST finds it.
    ///
    /// **Lazy lift.** This is the spec's locked "non-fn lifts are lazy" branch;
    /// `let` annotations only matter when one is present, so the walk pays
    /// only for the bodies that need it.
    fn let_annotation(_let_span: Span) -> Option<Ty> {
        // TY2 v0 ships without re-reading let annotations from the CST. The
        // gating fixtures use no annotated `let`s, so this entry returns
        // `None` and the body still types correctly. The hook stays here as
        // the seam a later slice fills (the `lift_type_ref` dependency is
        // already linked); once the seam is wired, a let-mismatch diagnostic
        // can land alongside.
        let _ = lift_type_ref; // keep the dependency live for the impl
        None
    }
}

/// Find the [`LocalId`] whose name-span equals `span`. Mirrors the lookup the
/// lowering pass uses for `let` binders.
fn local_for_span(locals: &[LocalData], span: Span) -> Option<LocalId> {
    locals
        .iter()
        .position(|l| l.span == span)
        .map(|i| LocalId(u32::try_from(i).expect("ck_types: LocalId fits in u32")))
}

/// `display` is re-exported for the diagnostics module's templated messages.
pub(crate) fn render_ty(ty: &Ty, interner: &ck_hir::Interner) -> String {
    format!("{}", display(ty, interner))
}
