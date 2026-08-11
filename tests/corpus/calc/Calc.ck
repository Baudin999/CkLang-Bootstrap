// Calc — the bodies for the evaluator declared in Calc.ckh.
//
// The shape to read for is docs/errors.md's two lanes:
//
//   - `eval` RETURNS its accountable error. `DivByZero` is produced as an
//     ordinary value in a `match` arm and flows out through the `or CalcErr`
//     return — exhaustive `match`, explicit propagation, no raise
//     (docs/errors.md · "Returned errors: exhaustive match, explicit
//     propagation"). There is no `?`-style operator in CkLang, so propagating a
//     sub-expression's error is the explicit `err: CalcErr -> { return err; }`
//     arm — a block-bodied arm, because `return` is a statement and an arm body
//     is an expression (docs/syntax.md).
//   - `evaluate` TRAPS the runtime's `IntegerOverflow` raise with a `trap` and
//     converts it into the returned `CalcErr::Overflow` — "the boundary pattern
//     that turns a raise into the accounted-for return lane" (docs/errors.md ·
//     "catch").
//
// Every construct is traceable to the design docs (cited inline); this file
// invents nothing. It is reference material, not a parser fixture.

mod Calc

// --- Evaluating both operands of a binary node ----------------------------
//
// Both binary variants need their two operands evaluated, with the first error
// short-circuiting. `combine` factors that out: it returns the pair `(i64,
// i64)` on success, or propagates whichever sub-expression failed. The two
// nested `match`es are the explicit propagation docs/errors.md mandates — each
// `err: CalcErr -> { return err; }` arm re-returns the inner error, which is exactly
// what puts `or CalcErr` on this signature (docs/errors.md). The pair is the
// NAMED tuple `(| l: i64, r: i64 |)` — components addressed by name, sealed —
// built from the positional literal `(| l, r |)` (plan_values_02.md §2a).
fn combine(left: Expr, right: Expr) -> (| l: i64, r: i64 |) or CalcErr {
  match eval(left) {
    err: CalcErr -> { return err; }
    l: i64 -> match eval(right) {
      err: CalcErr -> { return err; }
      r: i64 -> (| l, r |)
    }
  }
}

// --- The recursive evaluator ----------------------------------------------
//
// Structural recursion over `Expr`, bottoming out at `Lit`. `eval` and
// `combine` form a call cycle, so one of the two carries the recursion bound —
// `fn rec<8> eval`, the AST depth this app's expressions never exceed
// (recursion_bounds; the spelling that closed docs/open-questions.md). `+`, `*`, and `/`
// are `i64` arithmetic: on overflow the runtime *raises* `IntegerOverflow`
// rather than wrapping (docs/stdlib/type_primitives.md · "Integer overflow
// traps"), and `eval` deliberately does not catch it — that is `evaluate`'s job
// at the boundary. Division by zero is the one failure `eval` itself accounts
// for: the `true ->` arm yields `CalcErr::DivByZero` as the arm's value, so it
// leaves through the normal `or CalcErr` return (a RETURNED error — never
// raised, docs/errors.md). The non-empty `hint` is the error constructor's
// trailing argument (docs/effects.md · "The test block": the hint is the
// constructor's last argument).
fn rec<8> eval(expr: Expr) -> i64 or CalcErr {
  match expr {
    Expr::Lit { value } -> value

    Expr::Add { left, right } -> match combine(left, right) {
      err: CalcErr             -> { return err; }
      p: (| l: i64, r: i64 |)  -> p.l + p.r
    }

    Expr::Mul { left, right } -> match combine(left, right) {
      err: CalcErr             -> { return err; }
      p: (| l: i64, r: i64 |)  -> p.l * p.r
    }

    Expr::Div { left, right } -> match combine(left, right) {
      err: CalcErr             -> { return err; }
      p: (| l: i64, r: i64 |)  -> match p.r == 0 {
        true  -> CalcErr::DivByZero("cannot divide by zero")
        false -> p.l / p.r
      }
    }
  }
}

// --- The boundary: trap the overflow raise, return it ----------------------
//
// `evaluate` installs a `trap(ov: IntegerOverflow)` *before* it calls `eval`,
// so the handler is in scope for any raise the evaluation produces
// (docs/errors.md · "catch": a catch applies to raises after it in the
// enclosing lexical scope). On overflow the runtime raises `IntegerOverflow`;
// this catch resolves it by `return`ing a domain `CalcErr::Overflow` — the
// raise-to-return conversion docs/errors.md calls the boundary pattern. With no
// overflow, `eval(expr)` is `evaluate`'s result, carrying through any RETURNED
// `CalcErr::DivByZero` untouched. The result is a single uniform `or` surface:
// callers `match` one union and never install a `trap` of their own — the
// shape "drive raises to zero" aims for (docs/errors.md).
fn evaluate(expr: Expr) -> i64 or CalcErr {
  trap(ov: IntegerOverflow) {
    return CalcErr::Overflow("arithmetic overflowed the i64 range during evaluation");
  }
  eval(expr)
}
