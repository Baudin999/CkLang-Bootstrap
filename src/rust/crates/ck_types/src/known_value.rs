//! The checker's entry into the ONE compile-time value frame: which body
//! expressions the compiler KNOWS the integer value of.
//!
//! Owner ruling 2026-09-29: a value known at compile time that does not fit its
//! target type is a compile-time error. "Known" needs one definition, and this
//! compiler already has one: the module-`const` frame of
//! `ck_resolve::const_values`, which settles an integer literal, a reference to
//! a folded `const`, parentheses, and `+ - * / %` under CHECKED arithmetic. This
//! file walks the HIR shape of that same frame and hands the arithmetic and the
//! literal reading back to it ([`ck_resolve::fold_arith_exact`],
//! [`ck_resolve::read_int_text`]), so a value is known here by exactly the law
//! a `const` initializer is.
//!
//! An infix operator folds at whatever integer leaf it computes in, and its
//! exact answer must fit that leaf ([`Walker::refuse_unfit_infix`], E0764):
//! `200::u8 + 100::u8` is 300, refused, and `9223372036854775807 + 1` is 2^63,
//! refused. The machine op and the exact answer agree whenever the answer
//! fits, so a known value is always the number the program would compute.
//! A `::` of a known value is known ([`ExprKind::Coerce`]), at its target.
//!
//! A field of a `const` record is in the frame when its own initializer is:
//! `measured.myfile` for `const measured: Sizes = Sizes { myfile: 68 }` is 68,
//! read off the fold's per-field registry ([`ck_hir::Interner::const_field`]).
//!
//! A `let` local is NOT in the frame, whatever its initializer: `let a = 300;
//! (a + 211)::u8` narrows at runtime, as it did before the ruling. Neither is a
//! call result; the `const` frame folds none.
//!
//! A unary minus IS in the frame (owner ruling 2026-09-29: "`-1` is as known as
//! `258`"), through [`ck_resolve::fold_prefix`], the function the `const` fold
//! calls. Unlike a binary operator it folds at every integer width, because a
//! negation's exact answer and the machine op's agree whenever the answer fits
//! the type, and when it does not the checker refuses it where it stands
//! ([`Walker::refuse_unfit_negation`]): `-1::u8` is `-(1::u8)`, a `u8` whose
//! value is -1, E0764.

use ck_hir::{ExprId, ExprKind, ItemRef, Lit, Resolution, Symbol};

use crate::Ty;
use crate::check::Walker;
use crate::coerce::LiteralElement;
use crate::scalar;

/// The deepest operator nesting the walk follows, the same bounded-everything
/// cap the `const` fold's reference chain carries. Deeper is "not known".
const MAX_FOLD_DEPTH: u32 = 64;

impl Walker<'_> {
    /// The integer value of `expr` when the compiler knows it, else `None`.
    /// Called after `expr` is synthesized: an operator folds at the integer
    /// leaf its node types as, and only when the exact answer fits that leaf.
    /// One that does not was refused when it was synthesized (E0764,
    /// [`Self::refuse_unfit_infix`]), so a known value is always the number the
    /// machine op gives: `100::u8 + 100::u8` is 200 either way.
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
            // A field of a const record whose initializer folds is known by the
            // same fold (`measured.myfile`, `Project::measured.myfile`).
            ExprKind::FieldAccess {
                receiver,
                field_name,
            } => match &self.body.expr(*receiver).kind {
                ExprKind::Ref(Resolution::Item(ItemRef::Const(id))) => {
                    self.interner.const_field_int(*id, *field_name)
                }
                _ => None,
            },
            // Operators are data-last method calls: `a + b` is `add` with `b`
            // the receiver and `a` the single argument.
            ExprKind::MethodCall {
                receiver,
                method,
                args,
                ..
            } => {
                let ty = self.results.types.get(&expr)?;
                match args.as_slice() {
                    [] => self.known_prefix(*method, *receiver, ty, depth),
                    [lhs] => {
                        let exact = self.known_infix(*method, *lhs, *receiver, ty, depth)?;
                        let value = i64::try_from(exact).ok()?;
                        scalar::leaf_repr_of(ty, self.interner)?
                            .holds_int(value)
                            .then_some(value)
                    }
                    _ => None,
                }
            }
            // A coercion of a known value is that value in its target type,
            // which it fits: [`Self::synth_coerce_at`] refused it otherwise and
            // typed the node `Unknown`. `(LIMIT)::u8 + 10::u8` is a `u8` add.
            &ExprKind::Coerce { value } => {
                let ty = self.results.types.get(&expr)?;
                if !scalar::accepts_int_literal(ty, self.interner) {
                    return None;
                }
                self.known_int_at(value, depth + 1)
            }
            _ => None,
        }
    }

    /// The EXACT value of an infix operator application (`a + b`) whose node
    /// types as `ty`, when both operands are known and `ty` is an integer
    /// leaf: the frame's own arithmetic ([`ck_resolve::fold_arith_exact`]),
    /// wide enough that no pair of words overflows it. The answer may not fit
    /// `ty`; [`Self::refuse_unfit_infix`] is what refuses that.
    fn known_infix(
        &self,
        method: Symbol,
        lhs: ExprId,
        rhs: ExprId,
        ty: &Ty,
        depth: u32,
    ) -> Option<i128> {
        if !scalar::accepts_int_literal(ty, self.interner) {
            return None;
        }
        let lhs = self.known_int_at(lhs, depth + 1)?;
        let rhs = self.known_int_at(rhs, depth + 1)?;
        ck_resolve::fold_arith_exact(self.interner.resolve(method), lhs, rhs)
    }

    /// The type a synthesized infix operator records: `ty`, or `Unknown` after
    /// **E0764** when its known value does not fit `ty`, the type the operator
    /// computes in. `200::u8 + 100::u8` is 300 and `9223372036854775807 + 1`
    /// is 2^63; the machine op would answer 44 and -2^63, the wrap the owner
    /// ruling forbids. A runtime operand keeps the machine op.
    pub(crate) fn refuse_unfit_infix(
        &mut self,
        method: Symbol,
        lhs: ExprId,
        rhs: ExprId,
        ty: Ty,
        span: ck_span::Span,
    ) -> Ty {
        let known = self.known_infix(method, lhs, rhs, &ty, 0);
        self.refuse_known_unless_it_fits(known, ty, span)
    }

    /// The value of a prefix operator application (`-x`) whose node types as
    /// `ty`, when its operand is known: any integer leaf, not only the word.
    /// The answer is exact and may not fit `ty`; [`Self::refuse_unfit_negation`]
    /// is what refuses that.
    fn known_prefix(&self, method: Symbol, operand: ExprId, ty: &Ty, depth: u32) -> Option<i64> {
        if !scalar::accepts_int_literal(ty, self.interner) {
            return None;
        }
        let value = self.known_int_at(operand, depth + 1)?;
        ck_resolve::fold_prefix(self.interner.resolve(method), value)
    }

    /// The type a synthesized prefix operator records: `ty`, or `Unknown`
    /// after **E0764** when its known value does not fit `ty`. `-(1::u8)` is a
    /// `u8` whose value is -1; the machine op would answer 255, which is the
    /// truncation the owner ruling forbids.
    pub(crate) fn refuse_unfit_negation(
        &mut self,
        method: Symbol,
        operand: ExprId,
        ty: Ty,
        span: ck_span::Span,
    ) -> Ty {
        let known = self.known_prefix(method, operand, &ty, 0).map(i128::from);
        self.refuse_known_unless_it_fits(known, ty, span)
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
