//! Literal- and collection-synthesis methods of the body [`Walker`]. Split out
//! of `check.rs` (which keeps the dispatch, call-checking, and block walks) so
//! both files stay under the R3 per-file line-count cap. Each method reads the
//! optional `::<…>` turbofish off the CST and delegates the pin logic to
//! [`crate::value_turbofish`], the one home for the universal-pin readers.

use ck_hir::{ExprId, Lit};
use ck_span::Span;

use crate::check::Walker;
use crate::{Primitive, Ty};

impl Walker<'_> {
    /// Per-literal-kind synthesis. The `String` / `EmptyString` split reads
    /// the literal's source text (`""` is empty); everything else is uniform.
    /// For numeric literals (`Int` / `Float`) the CST is consulted for a
    /// **turbofish** child (`8::<I32>`) which, when present, pins the
    /// literal's type to the ascribed primitive instead of the default
    /// `Int` / `F64`. The universal-pin syntax is
    /// `docs/impl/type-system/inference.md#turbofish-the-universal-explicit-pin`.
    pub(crate) fn synth_lit_at(&mut self, lit: Lit, span: Span) -> Ty {
        match lit {
            Lit::Int | Lit::Float => self.synth_numeric_literal(lit, span),
            Lit::Bool => Ty::Primitive(Primitive::Bool),
            Lit::Char => Ty::Primitive(Primitive::Char),
            Lit::Str => {
                // The `Literal` node span can carry leading/trailing whitespace
                // trivia (e.g. the RHS of an infix `s != ""` spans ` ""`), so
                // trim before the emptiness test. Whitespace outside the quote
                // delimiters is never part of the literal's value, so trimming
                // is exact, not heuristic: an empty literal is `""` once the
                // surrounding trivia is gone (a quoted-whitespace value like
                // `" "` keeps its inner space and stays `String`).
                let text = self.src[span.start.to_usize()..span.end.to_usize()].trim();
                if text == "\"\"" {
                    Ty::EmptyString
                } else {
                    Ty::String
                }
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
}
