//! Per-module orchestration — pair every `fn` declaration with its resolved
//! body, lower it, and type-check it. The fixture harness (`ck_cktest`) calls
//! [`type_check_module`] once per page after [`lift_signatures`] has built
//! the project-global cache. Diagnostics flow back into the harness so the
//! `# expected: diagnostics` section sees the new E07xx codes.
//!
//! Bodies pair by handle, never by position: each `fn` / `test fn` body is
//! located through the resolver's `FnId`-keyed `bodies_by_fn` map, and each
//! actor `receive<T>` slot body through the span-keyed `slot_bodies`
//! side-channel (`MA2c` — the old positional cursor, which desynced when a
//! fixture mixed actors with fns, is retired). Consts and the remaining actor
//! slot kinds (`spawn` / `despawn` / `http`) are still unchecked here: consts
//! await the const-annotation lift, and the fn-shaped slots are the run-path
//! driver's concern (`ck_driver::compile::typecheck`).

use ck_diag::Diagnostic;
use ck_hir::{Interner, ModuleScope};
use ck_resolve::{ResolvedModule, lower_body};
use ck_syntax::{FnDecl, SyntaxNode};

use crate::ConstEvalBodies;
use crate::check::TypeckResults;
use crate::coherence::ProjectCoherenceTable;
use crate::fields::FieldTypeTable;
use crate::payload::PayloadTypeTable;
use crate::signature::SignatureTable;
use crate::trait_methods::TraitMethodTable;

/// One module's TY2 output: the per-`FnId` `TypeckResults` (in source order)
/// plus any new diagnostics raised by the walk.
#[derive(Default, Debug)]
pub struct ModuleTypecheck {
    pub bodies: Vec<TypeckResults>,
    pub diagnostics: Vec<Diagnostic>,
}

/// Type-check every `fn` / `test fn` body declared in `tree` against
/// `signatures`, and every actor `receive<T>` slot body with its seeded
/// binders (`MA2c`). Bodies are located by `FnId` (`bodies_by_fn`) and by slot
/// body span (`slot_bodies`) — see the module doc.
#[allow(clippy::too_many_arguments)]
// Reason: the per-module driver threads the project-global caches (signatures,
// coherence, field types) plus scope / interner / resolver through one entry
// point; bundling them would only move the unpacking inward.
pub fn type_check_module(
    tree: &SyntaxNode,
    src: &str,
    scope: &ModuleScope,
    resolved: &ResolvedModule,
    signatures: &SignatureTable,
    coherence: &ProjectCoherenceTable,
    trait_methods: &TraitMethodTable,
    const_eval: &ConstEvalBodies,
    field_types: &FieldTypeTable,
    payload_types: &PayloadTypeTable,
    interner: &mut Interner,
) -> ModuleTypecheck {
    let mut out = ModuleTypecheck::default();
    check_fn_bodies(
        tree,
        src,
        scope,
        resolved,
        signatures,
        coherence,
        trait_methods,
        const_eval,
        field_types,
        payload_types,
        interner,
        &mut out,
    );

    // TY8 — the `AssertViolation`-in-`or`-surface exclusion (E0724). A
    // signature-level check, independent of the body cursor: it scans every
    // `fn` declaration's declared return type (header-only fns included), so it
    // does not ride the body-checking path above.
    check_assert_violation_surfaces(tree, src, scope, signatures, interner, &mut out);

    // The value-parameter argument-form check (E0742,
    // `plan_parameters.md` §4): every type position naming a parameterized
    // declaration must fill its value slots with literals — the
    // const-parameterised surface is gated on the const-eval fork (OQ#25).
    // A whole-tree walk, independent of the body cursor.
    crate::param_args::check_value_param_args(tree, src, scope, interner, &mut out.diagnostics);
    // Every type position names a type, used or not (E0301).
    crate::lift::check_type_heads(tree, src, scope, interner, &mut out.diagnostics);

    // Field `= default` values are typed off the span-keyed side-channel,
    // independent of the fn-body cursor above ([`crate::field_defaults`]).
    crate::check_field_defaults(
        tree,
        src,
        scope,
        resolved,
        signatures,
        coherence,
        trait_methods,
        const_eval,
        field_types,
        payload_types,
        interner,
        &mut out,
    );

    out
}

/// Type-check every function the module declares against its lifted signature.
/// Extracted from [`type_check_module`] so that orchestrator stays under the R4
/// function cap.
///
/// The functions come from [`ck_resolve::module_fns`] — top-level `fn`,
/// `test fn` inner fn and `impl` method alike, already paired with their
/// `FnId`. This walk does not know which is which, and must not: an impl method
/// is a function, and the moment a pass here decides otherwise it grows a case
/// it can forget (see that module's doc for the hole this closed).
///
/// Bodies are keyed by `FnId` through the resolver's `bodies_by_fn` map — never
/// a positional cursor, so a fixture may freely mix actors with fns (the old
/// cursor's documented desync, retired with `MA2c`).
#[allow(clippy::too_many_arguments)]
// Reason: the same project-global caches `type_check_module` threads, passed
// straight through to `check_fn_by_id` — bundling them would only move the
// field-by-field unpacking inward.
fn check_fn_bodies(
    tree: &SyntaxNode,
    src: &str,
    scope: &ModuleScope,
    resolved: &ResolvedModule,
    signatures: &SignatureTable,
    coherence: &ProjectCoherenceTable,
    trait_methods: &TraitMethodTable,
    const_eval: &ConstEvalBodies,
    field_types: &FieldTypeTable,
    payload_types: &PayloadTypeTable,
    interner: &mut Interner,
    out: &mut ModuleTypecheck,
) {
    for f in ck_resolve::module_fns(tree, src, scope, interner) {
        check_fn_by_id(
            f.id,
            f.decl,
            src,
            scope,
            resolved,
            signatures,
            coherence,
            trait_methods,
            const_eval,
            field_types,
            payload_types,
            interner,
            out,
        );
    }
}

/// Type-check one function's body under the [`FnId`](ck_hir::FnId) that
/// identifies it: locate the resolved body through `bodies_by_fn`, lower it, and
/// check it against its lifted signature. Where the function was declared is not
/// a question this asks — [`ck_resolve::module_fns`] already settled identity.
///
/// A function with no body (a header-only declaration), no resolved body, or no
/// lifted signature is skipped — each was diagnosed upstream.
#[allow(clippy::too_many_arguments)]
// Reason: the same project-global caches `type_check_module` threads (see
// above), plus the identifying (`FnId`, decl) pair — bundling them would only
// move the field-by-field unpacking inward.
fn check_fn_by_id(
    id: ck_hir::FnId,
    fn_decl: FnDecl<'_>,
    src: &str,
    scope: &ModuleScope,
    resolved: &ResolvedModule,
    signatures: &SignatureTable,
    coherence: &ProjectCoherenceTable,
    trait_methods: &TraitMethodTable,
    const_eval: &ConstEvalBodies,
    field_types: &FieldTypeTable,
    payload_types: &PayloadTypeTable,
    interner: &mut Interner,
    out: &mut ModuleTypecheck,
) {
    let Some(body_node) = fn_decl.body() else {
        return;
    };
    let Some(&body_idx) = resolved.bodies_by_fn.get(&id) else {
        return;
    };
    let Some(resolved_body) = resolved.bodies.get(body_idx) else {
        return;
    };
    let body = lower_body(body_node, resolved_body, src, interner);
    let Some(signature) = signatures.fn_signature(id) else {
        return;
    };
    // Clone the signature so the borrow checker is happy: `check_fn_body`
    // takes `&mut interner`, which would conflict with `&Interner` held inside
    // `signatures`. The signature is tiny (a Vec<Ty> + Ty), so the clone cost
    // is negligible compared to the body walk.
    let signature_owned = signature.clone();
    let results = crate::check::check_fn_body(
        fn_decl,
        &body,
        resolved_body,
        &signature_owned,
        signatures,
        coherence,
        trait_methods,
        const_eval,
        field_types,
        payload_types,
        crate::SeatTypes::empty(),
        src,
        scope,
        interner,
        &mut out.diagnostics,
    );
    out.bodies.push(results);
}

/// TY8 E0724: scan every function's declared return type for an
/// `AssertViolation` tag in its `or`-surface and diagnose it. Runs over the same
/// [`ck_resolve::module_fns`] enumeration the body check does — an `impl`
/// method's return surface is a return surface — but reads only the *signature*,
/// so a header-only fn with no body is still scanned.
fn check_assert_violation_surfaces(
    tree: &SyntaxNode,
    src: &str,
    scope: &ModuleScope,
    signatures: &SignatureTable,
    interner: &mut Interner,
    out: &mut ModuleTypecheck,
) {
    for f in ck_resolve::module_fns(tree, src, scope, interner) {
        // A fn with no explicit `-> Ret` returns `Unit` — no surface to check.
        let Some(ret_type) = f.decl.return_type() else {
            continue;
        };
        let Some(signature) = signatures.fn_signature(f.id) else {
            continue;
        };
        if crate::check_util::surface_names_assert_violation(&signature.ret, interner) {
            out.diagnostics
                .push(crate::diag::e0724(ret_type.node().span));
        }
    }
}
