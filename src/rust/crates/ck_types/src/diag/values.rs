//! Diagnostic builders for the **value-type** codes (`plan_values.md`) — split
//! out of [`super`] (the E07xx builder module) to keep it under architectural
//! rule R3's file line-count cap, the same discipline as the `actors` sibling.

use ck_diag::Diagnostic;
use ck_hir::Interner;
use ck_span::Span;

use crate::Ty;
use crate::check_util::render_ty;

/// **E0741** — a value-logical operator (`&&` / `||` / `!`, B6a,
/// `plan_values.md` §10) applied to a non-`Bool` operand. The value-logical
/// connectives are boolean logic on `Bool` (SYMBOLS, distinct from the
/// type-algebra `and`/`or`/`not` WORDS): both operands of `&&`/`||` and the
/// operand of `!` must synthesize `Bool`. Fail-soft on `Unknown` (the caller's
/// `assignable` absorbs it). Single span on the offending operand; names the
/// operator symbol and the operand's synthesized type.
#[must_use]
pub fn e0741(operator: &str, operand_ty: &Ty, primary: Span, interner: &Interner) -> Diagnostic {
    Diagnostic::error(
        "E0741",
        format!(
            "the value-logical operator `{operator}` requires a `Bool` operand, \
             but this operand has type `{ty}`",
            ty = render_ty(operand_ty, interner),
        ),
        primary,
    )
}

/// **E0742** — a non-literal argument in a **named lowercase value-parameter**
/// slot (`plan_parameters.md` §4: the compiler accepts only literal parameter
/// arguments today; const-parameterised arguments and parameter arithmetic are
/// gated on the const-eval fork, OQ#25). Fires on `Name<n>` where the head's
/// declaration reads `newtype Name<size: Size>` — the slot is a value slot,
/// and `n` is a type expression, not a literal. One diagnostic per offending
/// slot, span on the argument.
#[must_use]
pub fn e0742(param: &str, head: &str, arg: &str, primary: Span) -> Diagnostic {
    Diagnostic::error(
        "E0742",
        format!(
            "the value parameter `{param}` of `{head}` takes a literal argument; \
             `{arg}` is not a literal"
        ),
        primary,
    )
}
