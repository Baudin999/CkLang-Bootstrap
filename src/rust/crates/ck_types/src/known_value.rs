//! The checker's entry into the ONE compile-time value frame: which body
//! expressions the compiler KNOWS the integer value of.
//!
//! Owner ruling 2026-09-29: a value known at compile time that does not fit its
//! target type is a compile-time error. "Known" needs one definition, and this
//! compiler already has one: the module-`const` frame of
//! `ck_resolve::const_values`, which settles an integer literal, a reference to
//! a folded `const`, parentheses, and `+ - * / %` under CHECKED arithmetic. This
//! file walks the HIR shape of that same frame and hands the arithmetic and the
//! literal reading back to it ([`ck_resolve::fold_arith`],
//! [`ck_resolve::read_int_text`]), so a value is known here by exactly the law
//! a `const` initializer is.
//!
//! A `let` local is NOT in the frame, whatever its initializer: `let a = 300;
//! (a + 211)::u8` narrows at runtime, as it did before the ruling. Neither is a
//! call result or a unary minus; the `const` frame folds neither.

use ck_hir::{ExprId, ExprKind, ItemRef, Lit, Resolution};

use crate::check::Walker;
use crate::coerce::LiteralElement;
use crate::scalar;

/// The deepest operator nesting the walk follows, the same bounded-everything
/// cap the `const` fold's reference chain carries. Deeper is "not known".
const MAX_FOLD_DEPTH: u32 = 64;

impl Walker<'_> {
    /// The integer value of `expr` when the compiler knows it, else `None`.
    /// Called after `expr` is synthesized: an operator folds only when its own
    /// synthesized type is the default `Int` word, the one width the frame's
    /// `i64` arithmetic computes. `200::u8 + 100::u8` is a `u8` add and is left
    /// alone rather than answered with a number the machine op would not give.
    pub(crate) fn known_int(&self, expr: ExprId) -> Option<i64> {
        self.known_int_at(expr, 0)
    }

    fn known_int_at(&self, expr: ExprId, depth: u32) -> Option<i64> {
        if depth > MAX_FOLD_DEPTH {
            return None;
        }
        let node = self.body.expr(expr);
        match &node.kind {
            ExprKind::Lit(Lit::Int) => self.int_literal_value(node.span),
            ExprKind::Ref(Resolution::Item(ItemRef::Const(id))) => self.interner.const_int(*id),
            // Operators are data-last method calls: `a + b` is `add` with `b`
            // the receiver and `a` the single argument.
            ExprKind::MethodCall {
                receiver,
                method,
                args,
                ..
            } => {
                let [lhs] = args.as_slice() else {
                    return None;
                };
                let word = self
                    .results
                    .types
                    .get(&expr)
                    .is_some_and(|ty| scalar::is_word_int_ty(ty, self.interner));
                if !word {
                    return None;
                }
                let lhs = self.known_int_at(*lhs, depth + 1)?;
                let rhs = self.known_int_at(*receiver, depth + 1)?;
                ck_resolve::fold_arith(self.interner.resolve(*method), lhs, rhs)
            }
            _ => None,
        }
    }

    /// The value of the integer literal at `span`. The span covers a trailing
    /// coercion target (`258::u8`), so the number is everything before the
    /// `::`, the split lowering's literal reader makes too.
    pub(crate) fn int_literal_value(&self, span: ck_span::Span) -> Option<i64> {
        let text = self.src.get(span.start.to_usize()..span.end.to_usize())?;
        ck_resolve::read_int_text(text.split("::").next()?.trim())
    }

    /// The facts the element-wise list coercion reads off each element of a
    /// list literal: its synthesized type, its span, its known value, and its
    /// exact measure when it is itself a literal container.
    pub(crate) fn literal_elements(&self, elements: &[ExprId]) -> Vec<LiteralElement> {
        elements
            .iter()
            .map(|&e| LiteralElement {
                ty: self
                    .results
                    .types
                    .get(&e)
                    .cloned()
                    .unwrap_or(crate::Ty::Unknown),
                span: self.body.expr(e).span,
                known: self.known_int(e),
                measure: self.literal_measure(e),
            })
            .collect()
    }
}
