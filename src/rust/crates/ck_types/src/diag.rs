//! Diagnostic builders for the four `E07xx` codes TY2 ships
//! (`docs/impl/type-system/TY2-bidirectional-core.md#diagnostic-shapes`).
//!
//! Each builder names the offending types in display form so the rendered
//! diagnostic reads like the table in the spec — e.g. "argument has type
//! String, parameter declared with type Int". Primary and secondary spans
//! match the templated shape; the rest of the diagnostic surface is
//! [`ck_diag::Diagnostic`].

use ck_diag::Diagnostic;
use ck_hir::Interner;
use ck_span::Span;

use crate::Ty;
use crate::check::render_ty;

/// **E0701** — wrong arity at a call site. Primary on the call's full span,
/// secondary on the callee's binding site, message gives expected vs found.
#[must_use]
pub fn e0701(expected: usize, found: usize, primary: Span, callee_def: Span) -> Diagnostic {
    Diagnostic::error(
        "E0701",
        format!(
            "expected {expected} argument{e_plural}, found {found}",
            e_plural = if expected == 1 { "" } else { "s" },
        ),
        primary,
    )
    .with_label(callee_def, "callee declared here")
}

/// **E0702** — argument-type mismatch. Primary on the offending argument,
/// secondary on the callee's parameter declaration.
#[must_use]
pub fn e0702(
    arg_ty: &Ty,
    param_ty: &Ty,
    primary: Span,
    callee_def: Span,
    interner: &Interner,
) -> Diagnostic {
    Diagnostic::error(
        "E0702",
        format!(
            "argument has type `{arg}`, parameter declared with type `{param}`",
            arg = render_ty(arg_ty, interner),
            param = render_ty(param_ty, interner),
        ),
        primary,
    )
    .with_label(callee_def, "parameter declared here")
}

/// **E0703** — the body's trailing expression mismatches the declared return.
/// Primary on the trailing expression, secondary on the `-> Ret` arrow.
#[must_use]
pub fn e0703(
    tail_ty: &Ty,
    ret_ty: &Ty,
    primary: Span,
    return_type_span: Span,
    interner: &Interner,
) -> Diagnostic {
    Diagnostic::error(
        "E0703",
        format!(
            "trailing expression of `-> {ret}` body cannot have type `{tail}`",
            ret = render_ty(ret_ty, interner),
            tail = render_ty(tail_ty, interner),
        ),
        primary,
    )
    .with_label(return_type_span, "declared return here")
}

/// **E0704** — the callee did not synthesize to a function type. Primary on
/// the callee expression, secondary on the callee's binding site.
#[must_use]
pub fn e0704(callee_ty: &Ty, primary: Span, callee_def: Span, interner: &Interner) -> Diagnostic {
    Diagnostic::error(
        "E0704",
        format!(
            "expected a function, found `{callee}`",
            callee = render_ty(callee_ty, interner),
        ),
        primary,
    )
    .with_label(callee_def, "bound here")
}
