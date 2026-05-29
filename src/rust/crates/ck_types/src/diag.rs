//! Diagnostic builders for the `E07xx` codes the type checker ships
//! (`docs/impl/type-system/TY2-synthesis-core.md#diagnostic-shapes`,
//! and TY3's
//! `docs/impl/type-system/TY3-generics-and-instantiation.md#diagnostic-shapes`).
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
use crate::instantiate::BindingOrigin;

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

/// **E0706** — a generic type argument could not be pinned from any source
/// (turbofish or arguments). Primary on the call expression, secondary on the
/// type-parameter's declaration in the callee header.
#[must_use]
pub fn e0706(param_name: &str, callee_name: &str, primary: Span, param_decl: Span) -> Diagnostic {
    Diagnostic::error(
        "E0706",
        format!("cannot determine type argument `{param_name}` for `{callee_name}`"),
        primary,
    )
    .with_label(param_decl, "type parameter declared here")
}

/// A label describing one binding source contributing to an E0707 conflict.
/// Built by the call-site walker from the [`BindingSource`] enum below; the
/// builder renders the label text from the kind so the spec's
/// "from {source 1}, from {source 2}" template lands consistently.
#[derive(Clone, Copy, Debug)]
pub struct BindingSource {
    pub kind: BindingOrigin,
    pub span: Span,
}

/// **E0707** — two binding sources pinned the same type variable to
/// mutually-incompatible concrete types. Primary on the call's argument-list
/// span (or on the turbofish, when one of the sources is the turbofish); one
/// secondary per binding source.
#[must_use]
pub fn e0707(
    param_name: &str,
    a_ty: &Ty,
    a_source: BindingSource,
    b_ty: &Ty,
    b_source: BindingSource,
    primary: Span,
    interner: &Interner,
) -> Diagnostic {
    let a = render_ty(a_ty, interner);
    let b = render_ty(b_ty, interner);
    let a_label = source_label(a_source.kind, &a);
    let b_label = source_label(b_source.kind, &b);
    Diagnostic::error(
        "E0707",
        format!(
            "conflicting bindings for `{param_name}`: `{a}` from {a_descr}, \
             `{b}` from {b_descr}",
            a_descr = source_phrase(a_source.kind),
            b_descr = source_phrase(b_source.kind),
        ),
        primary,
    )
    .with_label(a_source.span, a_label)
    .with_label(b_source.span, b_label)
}

/// The phrase used in the message body — e.g. "the i-th argument" or
/// "turbofish type argument j".
fn source_phrase(kind: BindingOrigin) -> String {
    match kind {
        BindingOrigin::Turbofish(i) => {
            format!("turbofish type argument {idx}", idx = i + 1)
        }
        BindingOrigin::Argument(i) => format!("argument {idx}", idx = i + 1),
    }
}

/// The label text attached to each binding-source secondary span.
fn source_label(kind: BindingOrigin, ty: &str) -> String {
    match kind {
        BindingOrigin::Turbofish(i) => {
            format!("turbofish type argument {idx} pins `{ty}`", idx = i + 1)
        }
        BindingOrigin::Argument(i) => {
            format!("argument {idx} pins `{ty}`", idx = i + 1)
        }
    }
}

/// **E0709** — a `(Trait, Type)` pair is implemented more than once in the
/// build closure (the [strict-orphan rule](../../../../docs/traits.md#strict-orphan-rule)).
/// Primary on the offending (second) impl's trait reference, secondary on the
/// first impl. Cross-file rendering of the secondary is deferred (the same hold
/// as E0501); within one file the label points at the prior impl directly.
#[must_use]
pub fn e0709(trait_name: &str, type_name: &str, primary: Span, prior: Span) -> Diagnostic {
    Diagnostic::error(
        "E0709",
        format!("`{trait_name}` is already implemented for `{type_name}`"),
        primary,
    )
    .with_label(prior, "first implementation here")
}

/// **E0708** — turbofish arity does not match the callee's generic-parameter
/// list. Primary on the turbofish, secondary on the callee's `<…>` declaration.
#[must_use]
pub fn e0708(
    callee_name: &str,
    expected: usize,
    found: usize,
    primary: Span,
    generic_decl: Span,
) -> Diagnostic {
    Diagnostic::error(
        "E0708",
        format!(
            "turbofish provides {found} type argument{f_plural}, `{callee_name}` declares {expected}",
            f_plural = if found == 1 { "" } else { "s" },
        ),
        primary,
    )
    .with_label(generic_decl, "type parameters declared here")
}
