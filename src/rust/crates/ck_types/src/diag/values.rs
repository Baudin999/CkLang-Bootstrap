//! Diagnostic builders for the **value-type** codes (`plan_values.md`) — split
//! out of [`super`] (the E07xx builder module) to keep it under architectural
//! rule R3's file line-count cap, the same discipline as the `actors` sibling.

use ck_diag::Diagnostic;
use ck_hir::Interner;
use ck_span::Span;

use crate::Ty;
use crate::check_util::render_ty;

/// **E0740** — a `bit` literal whose value is outside its `{0, 1}` domain (B5,
/// `plan_values.md` §2/§4/§10). A `bit` is a distinct scalar value type inhabited
/// only by `0` and `1`; an int literal pinned to `bit` — by annotation
/// (`let i: bit = 5`) or turbofish (`2::<bit>`) — whose value is neither is a
/// **compile-time** error, enforcing the type's domain at check time (an invalid
/// literal is a compile error, never a runtime raise). Single span on the
/// literal. Names the offending value.
#[must_use]
pub fn e0740(value: &str, primary: Span) -> Diagnostic {
    Diagnostic::error(
        "E0740",
        format!(
            "a `bit` literal must be `0` or `1` — `{value}` is outside the `bit` \
             type's domain (a `bit` is a value ∈ {{0, 1}})"
        ),
        primary,
    )
}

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
