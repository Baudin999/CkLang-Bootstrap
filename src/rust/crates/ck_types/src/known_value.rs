//! The checker's entry into the ONE compile-time value frame: which body
//! expressions the compiler KNOWS the integer value of.
//!
//! Owner ruling 2026-09-29: a value known at compile time that does not fit its
//! target type is a compile-time error. "Known" needs one definition, and this
//! compiler already has one: the module-`const` frame of
//! `ck_resolve::const_values`, which settles an integer literal, a reference to
//! a folded `const`, parentheses, `+ - * / %` and a prefix `-`. This file walks
//! the HIR shape of that same frame, reads a literal by the frame's own reader
//! ([`ck_resolve::read_int_text`]) and does the arithmetic by the one exact
//! integer fold every compile-time evaluator shares ([`ck_hir::exact_int`]), so
//! a value is known here by exactly the law a `const` initializer is.
//!
//! A field of a `const` record is in the frame when its own initializer is:
//! `measured.myfile` for `const measured: Sizes = Sizes { myfile: 68 }` is 68,
//! read off the fold's per-field registry ([`ck_hir::Interner::const_field`]).
//!
//! A `let` local is NOT in the frame, whatever its initializer: `let a = 300;
//! (a + 211)::u8` narrows at runtime, as it did before the ruling. Neither is a
//! call result; the `const` frame folds none.
//!
//! An operator folds at the scalar leaf it runs at, every integer width alike
//! (V5, "integers have one semantics"): `200::u8 + 100::u8` is a `u8` add whose
//! exact answer is 300, and `-1::u8` is `-(1::u8)`, a `u8` negation whose exact
//! answer is -1. The walk names that exact answer; when it does not fit the
//! operator's own type the checker refuses the operator where it stands
//! ([`Walker::refuse_unfit_known_op`], E0764), because the machine op would
//! refuse it at run time, and a refusal the compiler can see is a compile error
//! (Law 1). An operation with no answer at all (`1 << 64`, `x / 0`) is refused
//! the same way, with no number to name. A step whose operand is itself an
//! unfit answer or a refusal is not known, so one overflow is one diagnostic.

use ck_hir::{Arity, ExprId, ExprKind, IntOp, IntRefusal, ItemRef, Lit, Resolution, exact_int};

use crate::Ty;
use crate::check::Walker;
use crate::coerce::LiteralElement;
use crate::scalar;

/// The deepest operator nesting the walk follows, the same bounded-everything
/// cap the `const` fold's reference chain carries. Deeper is "not known".
const MAX_FOLD_DEPTH: u32 = 64;

impl Walker<'_> {
    /// The integer value of `expr` when the compiler knows it and it is an
    /// `i64` word, else `None`. Called after `expr` is synthesized.
    pub(crate) fn known_int(&self, expr: ExprId) -> Option<i64> {
        i64::try_from(self.known_exact_at(expr, None, 0)?.ok()?).ok()
    }

    /// The exact value of `expr`, which for an operator is its exact answer at
    /// its own type, fitting or not, or the refusal of an operator with no
    /// answer at all. `None` when the compiler does not know it. `ty` is the
    /// type of `expr` itself when the caller has it before it is recorded (an
    /// operator just synthesized).
    fn known_exact_at(
        &self,
        expr: ExprId,
        ty: Option<&Ty>,
        depth: u32,
    ) -> Option<Result<i128, IntRefusal>> {
        if depth > MAX_FOLD_DEPTH {
            return None;
        }
        let node = self.body.expr(expr);
        match &node.kind {
            ExprKind::Lit(Lit::Int) => self.int_literal_value(node.span).map(|v| Ok(v.into())),
            ExprKind::Ref(Resolution::Item(ItemRef::Const(id))) => {
                self.interner.const_int(*id).map(|v| Ok(v.into()))
            }
            // A field of a const record whose initializer folds is known by the
            // same fold (`measured.myfile`, `Project::measured.myfile`).
            ExprKind::FieldAccess {
                receiver,
                field_name,
            } => match &self.body.expr(*receiver).kind {
                ExprKind::Ref(Resolution::Item(ItemRef::Const(id))) => self
                    .interner
                    .const_field_int(*id, *field_name)
                    .map(|v| Ok(v.into())),
                _ => None,
            },
            // Operators are data-last method calls: `a + b` is `add` with `b`
            // the receiver and `a` the single argument; `-a` is `neg` over the
            // receiver alone.
            ExprKind::MethodCall {
                receiver,
                method,
                args,
                ..
            } => {
                let ty = ty.or_else(|| self.results.types.get(&expr))?;
                let repr = self.machine_int_repr(ty)?;
                let (op, arity) = IntOp::of_method(self.interner.resolve(*method))?;
                // An operand is held at the operator's type; one whose exact
                // value does not fit it, or that has no answer, was already
                // refused, and is not known.
                let held = |e: ExprId| {
                    repr.hold(self.known_exact_at(e, None, depth + 1)?.ok()?)
                        .ok()
                };
                Some(match (arity, args.as_slice()) {
                    (Arity::Binary, [lhs]) => exact_int(op, repr, held(*lhs)?, held(*receiver)?),
                    (Arity::Negation, []) => exact_int(op, repr, 0, held(*receiver)?),
                    _ => return None,
                })
            }
            // A coercion of a known value is that value in its target type,
            // which it fits: `synth_coerce_at` refused it otherwise and typed
            // the node `Unknown`. `(LIMIT)::u8 + 10::u8` is a `u8` add.
            &ExprKind::Coerce { value } => {
                let ty = ty.or_else(|| self.results.types.get(&expr))?;
                if !scalar::accepts_int_literal(ty, self.interner) {
                    return None;
                }
                self.known_exact_at(value, None, depth + 1)
            }
            _ => None,
        }
    }

    /// The repr of `ty` when it is a machine integer leaf, whose operators are
    /// the floor's own arithmetic (`Prelude.ck`). A `newtype` over a scalar is
    /// not one: its operators are whatever its impls say.
    fn machine_int_repr(&self, ty: &Ty) -> Option<ck_hir::LeafRepr> {
        let Ty::Nominal { id, .. } = ty else {
            return None;
        };
        if !scalar::accepts_int_literal(ty, self.interner)
            || self.interner.newtype_scalar_target(*id).is_some()
        {
            return None;
        }
        scalar::leaf_repr_of(ty, self.interner)
    }

    /// The type an operator application records: `ty`, or `Unknown` after
    /// **E0764** when its known exact answer does not fit `ty` or it has no
    /// answer. `-(1::u8)` is a `u8` whose value is -1 and
    /// `9223372036854775807 + 1` an `Int` whose value is 2^63; `1 << 64` and
    /// `x / 0` have none. The machine op would refuse each at run time, and a
    /// refusal the compiler can see is a compile error.
    pub(crate) fn refuse_unfit_known_op(
        &mut self,
        expr: ExprId,
        ty: Ty,
        span: ck_span::Span,
    ) -> Ty {
        let known = self.known_exact_at(expr, Some(&ty), 0);
        match known {
            Some(Err(why)) => {
                let diag = crate::diag::e0764_no_answer(why, &ty, span, self.interner);
                self.diagnostics.push(diag);
                Ty::Unknown
            }
            Some(Ok(value))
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
