//! The **compile-time DI dispatch** over an emit path's lowered bodies —
//! [`resolve_dispatch`], split out of [`super`] for the R3 file-LoC cap that
//! file sat exactly at when the provider call surface (owner ruling #37(b))
//! widened it.
//!
//! Moved verbatim; the only change is the one the slice made anyway — the
//! decision now takes the roster join beside the provider table, because a
//! stateful provider operation resolves to a DECLARED INSTANCE and the refusal
//! for zero / two / transient is the call site's.

use ck_codegen::OpDispatch;
use ck_diag::Diagnostic;
use ck_hir::Interner;
use ck_lower::floor_ir;
use ck_resolve::ProviderTable;

use crate::config::EnvConfig;
use crate::dispatch::build_op_dispatch;
use crate::user_fns::LoweredUserFn;

use super::{CompileError, render_all};

/// Build the compile-time DI dispatch over the entry body plus every user-fn body
/// (one seen-set across all), rendering any resolution diagnostics against
/// `label`. A concrete provider call needs no entry; an interface op resolves to
/// its sole provider `fn`, and a 0 / 2+ provider count is a resolution error. The
/// production paths carry no test mocks, so the pre-binding map is empty; the
/// test path builds its own mock-aware dispatch (E2, [`test_compile`]).
///
/// `user_fns` is the entry's same-module callees; `cross_fns` is its cross-module
/// **direct** callees — the meta/supervisor floor AND (the slot-fn law) the app
/// actor's `spawn` slot body, which Bootstrap calls directly (`Main::Main::spawn()`).
/// Both are dispatch-independent bodies (lowering preserves `Op` refs), so an
/// interface op in a slot body dispatches to its provider exactly like one in
/// `fn main` — the fifth spine slots join.
#[allow(clippy::too_many_arguments)] // Reason: the dispatch inputs are irreducible — bodies, DI tables, config, interner, plus the render label + source the diagnostics blame.
pub(super) fn resolve_dispatch(
    entry: &floor_ir::Body,
    user_fns: &[LoweredUserFn<'_>],
    cross_fns: &[LoweredUserFn<'_>],
    providers: (&ProviderTable, &crate::instances::ProviderInstances),
    config: &EnvConfig,
    interner: &Interner,
    label: &str,
    src: &str,
    lowered: &std::collections::HashSet<ck_hir::OpId>,
    provider_diags: &[Diagnostic],
) -> Result<OpDispatch, CompileError> {
    let mut bodies: Vec<&floor_ir::Body> = Vec::with_capacity(user_fns.len() + cross_fns.len() + 1);
    bodies.push(entry);
    bodies.extend(user_fns.iter().map(|u| &u.body));
    bodies.extend(cross_fns.iter().map(|u| &u.body));
    let no_mocks = std::collections::HashMap::new();
    let (providers, instances) = providers;
    let (dispatch, call_diags) = build_op_dispatch(
        &bodies, providers, instances, config, interner, lowered, &no_mocks,
    );
    // The provider TABLE's diagnostics first: E0507 says what a provider is
    // missing, E0503 says which call fell over it, and the fix is at the former.
    let mut diags = provider_diags.to_vec();
    diags.extend(call_diags);
    if !diags.is_empty() {
        return Err(CompileError::FrontEnd(render_all(&diags, label, src)));
    }
    Ok(dispatch)
}
