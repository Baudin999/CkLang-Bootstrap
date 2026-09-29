//! Literal- and collection-synthesis methods of the body [`Walker`]. Split out
//! of `check.rs` (which keeps the dispatch, call-checking, and block walks) so
//! both files stay under the R3 per-file line-count cap. Each method reads the
//! optional `::<…>` turbofish off the CST and delegates the pin logic to
//! [`crate::value_turbofish`], the one home for the universal-pin readers.

use ck_hir::{ExprId, ExprKind, Lit};
use ck_span::Span;
use ck_syntax::{SyntaxChild, SyntaxKind};

use crate::check::Walker;
use crate::{Ty, scalar};

impl Walker<'_> {
    /// The source text of a string literal's own `StringLit` token (`"…"`) —
    /// located inside the `Literal` CST node at `lit_span`, so a trailing
    /// coercion target (`"hi"::String<8>`) or leading trivia in the node span
    /// never leaks into the byte measure. `None` when no body CST is threaded
    /// (the fail-soft caller falls back to the trivia-trimmed whole span).
    fn string_token_text(&self, lit_span: Span) -> Option<&str> {
        let root = self.body_cst?;
        let lit_node =
            crate::value_turbofish::find_node_with_span(root, lit_span, SyntaxKind::Literal)?;
        lit_node.children.iter().find_map(|c| match c {
            SyntaxChild::Token(t) if t.kind == SyntaxKind::StringLit => {
                Some(&self.src[t.span.start.to_usize()..t.span.end.to_usize()])
            }
            _ => None,
        })
    }

    /// The §2 **measure** of a string literal — the UTF-8 byte length of its
    /// **decoded value** — and whether that value is empty (the `""` former).
    ///
    /// Read from the literal's own `StringLit` TOKEN, never the enclosing
    /// `Literal` node span: the node span can include a trailing coercion target
    /// (`"hi"::String<8>`, §1b) or leading trivia, either of which would corrupt
    /// the measure.
    ///
    /// The bytes are counted by [`ck_hir::str_literal_measure`], the same decoder
    /// the lowering pass emits with, because §2's measure is the length of the
    /// *value* and not of its spelling: a `\"` is ONE byte. Counting the raw
    /// spelling instead over-measures every escaped literal — which merely
    /// over-buckets a self-type, but would *falsely reject* correct source once
    /// the measure fit-gates §1.4's coercion (a 62-byte HTML fragment with four
    /// `\"` spells 66). A malformed token (the lexer already refused it) falls
    /// back to the raw spelling.
    fn string_measure(&self, lit_span: Span) -> (u64, bool) {
        let text = self.string_token_text(lit_span).unwrap_or_else(|| {
            // Fail-soft (no CST): the whole-span text, trivia-trimmed.
            self.src[lit_span.start.to_usize()..lit_span.end.to_usize()].trim()
        });
        let measure = ck_hir::str_literal_measure(text)
            .unwrap_or_else(|| text.len().saturating_sub(2) as u64);
        (measure, measure == 0)
    }

    /// The §2 **measure** of an expression when its exact extent is written in
    /// its own text — a list literal's element count, or a string literal's UTF-8
    /// byte length. This is the quantity §1.4's container clause gates on, and it
    /// is deliberately NOT the source type's bound: a literal self-types at
    /// `bucket(measure)`, which over-states it (`[1, 2, 3]` measures 3 but is a
    /// `List<Int, 4>`), and §1.4 says "only the real measure gates, never the
    /// bucket".
    ///
    /// `None` for every other expression — a local, a call result, a scalar.
    /// Those have no compile-time extent to construct at the target bound, so
    /// §1.4 defers them (a runtime container→container copy is §5).
    pub(crate) fn literal_measure(&self, expr: ExprId) -> Option<u64> {
        let expr = self.body.expr(expr);
        match &expr.kind {
            ExprKind::List { elements } => Some(elements.len() as u64),
            ExprKind::Lit(Lit::Str) => Some(self.string_measure(expr.span).0),
            _ => None,
        }
    }

    /// Per-literal-kind synthesis. The `String` / `EmptyString` split reads
    /// the literal's source text (`""` is empty); everything else is uniform.
    /// For numeric literals (`Int` / `Float`) the CST is consulted for a
    /// **turbofish** child (`8::<i32>`) which, when present, pins the
    /// literal's type to the ascribed primitive instead of the default
    /// `Int` / `F64`. The universal-pin syntax is
    /// `docs/impl/type-system/inference.md#turbofish-the-universal-explicit-pin`.
    pub(crate) fn synth_lit_at(&mut self, lit: Lit, span: Span) -> Ty {
        match lit {
            Lit::Int | Lit::Float => self.synth_numeric_literal(lit, span),
            // The literal-form ties: `true`/`false` is a value of the declared
            // `Bool` leaf, `'c'` of the declared `Char` leaf (resolution
            // through the well-known registry, `crate::scalar`).
            Lit::Bool => scalar::bool_ty(self.interner),
            Lit::Char => scalar::char_ty(self.interner),
            Lit::Str => {
                let (content_bytes, is_empty) = self.string_measure(span);
                self.synth_string_literal(content_bytes, is_empty, span)
            }
            // A backtick pattern literal names no nominal type in Rust (the
            // sigil→type table is forbidden, `plan_literals` §0). Synthesis-only
            // threads no expected type down to a literal site, so a bare pattern
            // literal self-types fail-soft to `Unknown` — the smallest lawful
            // mechanism; its declared type is fixed at the `const … : Pattern =`
            // annotation, the const-annotation-lift site (a later slice). In
            // this slice a pattern literal appears only in such (unchecked)
            // const initializers, so this arm is the fail-soft floor, not a
            // load-bearing type.
            Lit::Pattern => Ty::Unknown,
            // An exotic literal (`#12121200`) SELF-TYPES to the newtype its
            // `Literal` claim named (`plan_literals` §5, §1.1): the driver
            // resolved the claim to `tid` at lower time and carried it here, so
            // the checker names no type — it just wraps the resolved id. An
            // unregistered claim never reaches this arm (it lowered fail-soft to
            // `Unsupported` → `Unknown`), so there is no by-name fallback.
            Lit::Typed(tid, _bits) => Ty::nominal(tid, Vec::new()),
        }
    }

    /// Type a general postfix coercion `value::Type` (§1b): synth the receiver,
    /// then hand its type + the coercion node's span to the shared reader
    /// ([`crate::value_turbofish::synth_coercion`]), which reads the written
    /// target off the CST and applies the ONE §1.4 coercion law. The receiver's
    /// own type is recorded by the `synth` call; this node's type is the target.
    ///
    /// A receiver whose value the compiler knows (`(250 + 8)::u8`,
    /// `(LIMIT)::u8`) must fit the target: E0764 otherwise, owner ruling
    /// 2026-09-29 ([`crate::coerce::refuse_unfit_known`]). A runtime receiver
    /// narrows as it always has.
    pub(crate) fn synth_coerce_at(&mut self, value: ExprId, span: Span) -> Ty {
        let value_ty = self.synth(value);
        let target = crate::value_turbofish::synth_coercion(
            value_ty,
            span,
            self.body_cst,
            self.src,
            self.scope,
            self.caller_generics,
            self.interner,
            self.diagnostics,
        );
        self.refuse_known_unless_it_fits(self.known_int(value), target, self.body.expr(value).span)
    }

    /// Synthesize a numeric literal honoring any turbofish.
    ///
    /// Delegates to [`crate::value_turbofish::synth_numeric_literal`]; the
    /// reader lives there so the variant-ref + numeric-literal turbofish
    /// machinery sits in one module rather than threaded through the body
    /// walker. An integer literal's value must then fit the type it coerced
    /// into: `258::u8` is E0764, never 2 (owner ruling 2026-09-29).
    fn synth_numeric_literal(&mut self, lit: Lit, span: Span) -> Ty {
        let ty = crate::value_turbofish::synth_numeric_literal(
            lit,
            span,
            self.body_cst,
            self.src,
            self.scope,
            self.caller_generics,
            self.interner,
            self.diagnostics,
        );
        let known = match lit {
            Lit::Int => self.int_literal_value(span),
            _ => None,
        };
        self.refuse_known_unless_it_fits(known, ty, span)
    }

    /// The coerced type `ty`, or `Unknown` (absorbing the cascade) when a
    /// `known` value does not fit it: the known-value clause applied at a `::`
    /// surface.
    pub(crate) fn refuse_known_unless_it_fits(
        &mut self,
        known: Option<i64>,
        ty: Ty,
        span: Span,
    ) -> Ty {
        match known {
            Some(value)
                if crate::coerce::refuse_unfit_known(
                    value,
                    &ty,
                    span,
                    self.interner,
                    self.diagnostics,
                ) =>
            {
                Ty::Unknown
            }
            _ => ty,
        }
    }

    /// Synthesize a string literal honoring any `::<String<N>>` coercion
    /// turbofish (values V4). Delegates to
    /// [`crate::value_turbofish::synth_string_literal`] — the reader lives there
    /// beside the numeric-literal turbofish, one home for the machinery.
    fn synth_string_literal(&mut self, content_bytes: u64, is_empty: bool, span: Span) -> Ty {
        crate::value_turbofish::synth_string_literal(
            content_bytes,
            is_empty,
            span,
            self.body_cst,
            self.src,
            self.scope,
            self.caller_generics,
            self.interner,
            self.diagnostics,
        )
    }

    /// Synthesize a `[ … ]` list literal. Walks every element first (totality:
    /// the side-table records a type for each element id), then delegates the
    /// element-type / size-bound rule and the E0713 / E0714 / E0715
    /// diagnostics to [`crate::value_turbofish::synth_list_literal`], which
    /// reads the optional `::<Elem, Bound>` turbofish off the CST.
    pub(crate) fn synth_list_at(&mut self, elements: &[ExprId], span: Span) -> Ty {
        for e in elements {
            self.synth(*e);
        }
        let facts = self.literal_elements(elements);
        crate::value_turbofish::synth_list_literal(
            &facts,
            span,
            self.body_cst,
            self.src,
            self.scope,
            self.caller_generics,
            self.interner,
            self.diagnostics,
        )
    }

    /// Synthesize a `(| … |)` structural tuple literal: its type is the
    /// `(| T1, T2 |)` over its components' synthesized types, in source order.
    /// Every component is walked first (totality: the side-table records a type
    /// for each). Component labels are cosmetic (identity is positional, by the
    /// ordered component types), so they are not carried. Built through
    /// [`Ty::tuple`], so an `Unknown` component poisons the whole tuple (the
    /// absorbing rule), suppressing cascades exactly as lists / records do.
    pub(crate) fn synth_tuple_at(&mut self, components: &[ExprId]) -> Ty {
        let component_tys: Vec<Ty> = components.iter().map(|c| self.synth(*c)).collect();
        Ty::tuple(component_tys)
    }

    /// Synthesize a `receiver[index]` index-read (slice P2.4). Both operands are
    /// walked first (totality: the side-table records a type for each), then the
    /// read's type is the receiver's **element type** — the first non-value
    /// argument of a bounded collection's `Nominal` type (`List<Elem, N>`'s
    /// `Elem`). A receiver whose type is not a type-argument-carrying nominal
    /// (the checker fail-soft path, or a not-yet-modelled receiver) yields
    /// [`Ty::Unknown`], exactly as an unsupported form does.
    ///
    /// A **provable** overrun refuses here (**E0756**,
    /// [`Self::check_index_in_bound`]); a runtime index carries no provable
    /// fact and is left exactly as it was.
    pub(crate) fn synth_index_at(&mut self, receiver: ExprId, index: ExprId) -> Ty {
        let recv = self.synth(receiver);
        let _index_ty = self.synth(index);
        if let Ty::Nominal { args, .. } = recv {
            self.check_index_in_bound(&args, index);
            return args
                .into_iter()
                .find(|a| !matches!(a, Ty::Value { .. }))
                .unwrap_or(Ty::Unknown);
        }
        Ty::Unknown
    }

    /// **E0756** — refuse `xs[K]` when `K` is a written literal and the
    /// receiver's type carries a written bound `N`, and `K >= N`.
    ///
    /// Both numbers come from source, so whether the slot exists is a number
    /// the compiler computes (Law 1) — a compile error, never a runtime range
    /// check. It fires for a READ and for a `with mut` store identically: the
    /// index projection is one construct, so it carries one law (Law 2).
    ///
    /// Silent on everything not provable: a runtime index (no literal), an
    /// unbounded receiver type (no `N`), a non-decimal literal spelling. Silent
    /// too on the FILL LEVEL — how many elements were written is dynamic
    /// (`0..=N`, docs/stdlib.md) and this is not the place that question is
    /// answered: the run-time length guard beside this check is (`ck_lower`'s
    /// `list_slot`, owner ruling 2026-09-29).
    fn check_index_in_bound(&mut self, args: &[Ty], index: ExprId) {
        let Some(bound) = crate::coerce::container_bound(args) else {
            return;
        };
        let node = self.body.expr(index);
        if !matches!(node.kind, ExprKind::Lit(Lit::Int)) {
            return;
        }
        let span = node.span;
        let Some(written) = self.decimal_literal(span) else {
            return;
        };
        if written >= bound {
            self.diagnostics
                .push(crate::diag::e0756(written, bound, span));
        }
    }

    /// The value of a **decimal** integer literal at `span`, underscores
    /// stripped. `None` for any other spelling (a hex/binary literal, a suffix,
    /// a span the source does not cover) — the caller then has no provable
    /// number and stays silent rather than guessing one.
    fn decimal_literal(&self, span: Span) -> Option<u64> {
        let text = self
            .src
            .get(span.start.to_usize()..span.end.to_usize())?
            .trim();
        let digits: String = text.chars().filter(|c| *c != '_').collect();
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        digits.parse().ok()
    }
}
