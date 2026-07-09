//! Diagnostic builders for the **value-type** codes (`plan_values.md`) — split
//! out of [`super`] (the E07xx builder module) to keep it under architectural
//! rule R3's file line-count cap, the same discipline as the `actors` sibling.

use ck_diag::Diagnostic;
use ck_span::Span;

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
