//! Diagnostic builders for the **`where`-predicate / constraint** codes (TY4,
//! `docs/impl/type-system/TY4-constraints-and-coherence.md`) — split out of
//! [`super`] (the E07xx builder module) to keep it under architectural rule
//! R3's file line-count cap, the same discipline as the `actors` / `values`
//! siblings. The call-site predicate check ([`crate::predicate_check`]) is the
//! sole caller.

use ck_diag::Diagnostic;
use ck_span::Span;

/// **E0710** — a `where`-predicate is not satisfied at a call site where the
/// constrained type variable is **concrete**. Primary on the call expression,
/// message naming the failing leaf (`T is Show`) and the concrete type the
/// bound was checked against; secondary on the bound's declaration in the
/// callee's `where`-clause.
#[must_use]
pub fn e0710_concrete(
    constrained: &str,
    bound: &str,
    concrete: &str,
    primary: Span,
    bound_decl: Span,
) -> Diagnostic {
    Diagnostic::error(
        "E0710",
        format!(
            "unsatisfied bound `{constrained} is {bound}`: `{concrete}` does not satisfy `{bound}`"
        ),
        primary,
    )
    .with_label(bound_decl, "bound declared here")
}

/// **E0710** — a `where`-predicate could not be **discharged** by the enclosing
/// fn's `where`-clause: a generic body calls a callee that needs `T is Bound`,
/// but the surrounding signature does not state it. Primary on the call; the
/// message is the uniform AI-readable remediation — the exact atom to paste at
/// the signature
/// ([TY4 · hypothesis discharge](../../../../docs/impl/type-system/TY4-constraints-and-coherence.md#predicate-hypothesis-discharge--the-where-bound-carries-through-the-body)).
/// Secondary on the callee's bound declaration.
#[must_use]
pub fn e0710_discharge(
    callee: &str,
    outer_var: &str,
    bound: &str,
    primary: Span,
    bound_decl: Span,
) -> Diagnostic {
    Diagnostic::error(
        "E0710",
        format!("to call `{callee}`, add `{outer_var} is {bound}` to the enclosing `where`-clause"),
        primary,
    )
    .with_label(bound_decl, "bound declared here")
}

/// **E0712** — a `where T is Ord` predicate (or any not-yet-landed comparison
/// trait) was reached. A deliberate **stub** retired when the stdlib pass lands
/// the comparison trait
/// ([TY4 · what's open](../../../../docs/impl/type-system/TY4-constraints-and-coherence.md#whats-open),
/// the `E0402` retirement precedent). Primary on the call, secondary on the
/// bound declaration.
#[must_use]
pub fn e0712(bound: &str, primary: Span, bound_decl: Span) -> Diagnostic {
    Diagnostic::error(
        "E0712",
        format!("trait `{bound}` is not yet available"),
        primary,
    )
    .with_label(bound_decl, "bound declared here")
}

/// **E0750** — a `where`-predicate with a **union bound** (`T is i8 or … or
/// u64`) is not satisfied: the concrete type substituted for the constrained
/// variable is a member of *none* of the enumerated types. This is the enforcer
/// for the Floor scalar-ISA `where`-lists (`Floor.ck`) — `Floor::iadd::<String>`
/// is a compile error because `String` is not in the leaf's union. Primary on
/// the call, message naming the failing leaf (`T is i8 or … or u64`) and the
/// concrete type it was checked against; secondary on the union's declaration in
/// the callee's `where`-clause. The union-bound sibling of the single-leaf
/// [`e0710_concrete`].
#[must_use]
pub fn e0750(
    constrained: &str,
    bound: &str,
    concrete: &str,
    primary: Span,
    bound_decl: Span,
) -> Diagnostic {
    Diagnostic::error(
        "E0750",
        format!(
            "unsatisfied bound `{constrained} is {bound}`: `{concrete}` is not one of `{bound}`"
        ),
        primary,
    )
    .with_label(bound_decl, "bound declared here")
}
