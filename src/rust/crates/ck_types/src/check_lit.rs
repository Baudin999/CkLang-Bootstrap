//! Literal- and collection-synthesis methods of the body [`Walker`]. Split out
//! of `check.rs` (which keeps the dispatch, call-checking, and block walks) so
//! both files stay under the R3 per-file line-count cap. Each method reads the
//! optional `::<…>` turbofish off the CST and delegates the pin logic to
//! [`crate::value_turbofish`], the one home for the universal-pin readers.

use ck_hir::{ExprId, Lit};
use ck_span::Span;

use crate::check::Walker;
use crate::{Ty, scalar};

impl Walker<'_> {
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
                // The `Literal` node span can carry leading/trailing whitespace
                // trivia (e.g. the RHS of an infix `s != ""` spans ` ""`), so
                // trim before the emptiness test. Whitespace outside the quote
                // delimiters is never part of the literal's value, so trimming
                // is exact, not heuristic: an empty literal is `""` once the
                // surrounding trivia is gone (a quoted-whitespace value like
                // `" "` keeps its inner space and stays `String`).
                let text = self.src[span.start.to_usize()..span.end.to_usize()].trim();
                let is_empty = text == "\"\"";
                // The measure is the UTF-8 byte length of the content between the
                // quotes (`plan_values_02.md` §2). A `::<String<N>>` turbofish, if
                // present, coerces the literal to the bounded target (fit-gated);
                // otherwise `""` → `EmptyString`, `"hello"` → `String<bucket>`.
                let content_bytes = text.len().saturating_sub(2) as u64;
                self.synth_string_literal(content_bytes, is_empty, span)
            }
        }
    }

    /// Synthesize a numeric literal honoring any turbofish.
    ///
    /// Delegates to [`crate::value_turbofish::synth_numeric_literal`]; the
    /// reader lives there so the variant-ref + numeric-literal turbofish
    /// machinery sits in one module rather than threaded through the body
    /// walker.
    fn synth_numeric_literal(&mut self, lit: Lit, span: Span) -> Ty {
        crate::value_turbofish::synth_numeric_literal(
            lit,
            span,
            self.body_cst,
            self.src,
            self.scope,
            self.caller_generics,
            self.interner,
            self.diagnostics,
        )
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
        let elem_tys: Vec<Ty> = elements.iter().map(|e| self.synth(*e)).collect();
        let elem_spans: Vec<Span> = elements.iter().map(|e| self.body.expr(*e).span).collect();
        crate::value_turbofish::synth_list_literal(
            &elem_tys,
            &elem_spans,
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
    /// [`Ty::Unknown`], exactly as an unsupported form does. Bounds-checking and
    /// the "not indexable" diagnostic are later slices — the run path is
    /// resolve-only today.
    pub(crate) fn synth_index_at(&mut self, receiver: ExprId, index: ExprId) -> Ty {
        let recv = self.synth(receiver);
        let _index_ty = self.synth(index);
        if let Ty::Nominal { args, .. } = recv {
            return args
                .into_iter()
                .find(|a| !matches!(a, Ty::Value { .. }))
                .unwrap_or(Ty::Unknown);
        }
        Ty::Unknown
    }
}
