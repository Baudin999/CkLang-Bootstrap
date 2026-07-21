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
use ck_syntax::{ActorDecl, DeclHead, FnDecl, SyntaxNode, child_nodes};

use crate::ConstEvalBodies;
use crate::check::TypeckResults;
use crate::coherence::ProjectCoherenceTable;
use crate::fields::FieldTypeTable;
use crate::payload::PayloadTypeTable;
use crate::receive_body::check_receive_body;
use crate::receive_set::{ReceiveSetTable, check_receive_slot_uniqueness, receive_message_ty};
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
    receive_sets: &ReceiveSetTable,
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
        receive_sets,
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
        receive_sets,
        interner,
        &mut out,
    );

    out
}

/// Walk the module's top-level declarations in source order, type-checking each
/// `fn` / `test fn` body against its lifted signature and each actor's
/// `receive<T>` slot body with its seeded binders (`MA2c`). Extracted from
/// [`type_check_module`] so that orchestrator stays under the R4 function cap.
///
/// Bodies are keyed by `FnId` through the resolver's `bodies_by_fn` map (and
/// receive slots by body span through `slot_bodies`) — never a positional
/// cursor, so a fixture may freely mix actors with fns (the old cursor's
/// documented desync, retired with `MA2c`).
#[allow(clippy::too_many_arguments)]
// Reason: the same project-global caches `type_check_module` threads, passed
// straight through to `check_one_fn` — bundling them would only move the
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
    receive_sets: &ReceiveSetTable,
    interner: &mut Interner,
    out: &mut ModuleTypecheck,
) {
    for node in child_nodes(tree) {
        if let Some(decl) = DeclHead::from_node(node) {
            check_decl(
                decl,
                src,
                scope,
                resolved,
                signatures,
                coherence,
                trait_methods,
                const_eval,
                field_types,
                payload_types,
                receive_sets,
                interner,
                out,
            );
        }
    }
}

/// Type-check one top-level declaration's body (or bodies). An ordinary `fn` and
/// a `test fn`'s inner fn check identically ([`check_one_fn`]); an actor
/// contributes its `receive<T>` slot bodies (`MA2c` — the other slot kinds are
/// the run-path driver's concern); an `impl` block contributes its method bodies
/// (T-1b, [`check_impl_methods`]). Records / `data` / newtypes / aliases / a
/// `trait` / a `const` have no fn body checked here.
#[allow(clippy::too_many_arguments)]
fn check_decl(
    decl: DeclHead<'_>,
    src: &str,
    scope: &ModuleScope,
    resolved: &ResolvedModule,
    signatures: &SignatureTable,
    coherence: &ProjectCoherenceTable,
    trait_methods: &TraitMethodTable,
    const_eval: &ConstEvalBodies,
    field_types: &FieldTypeTable,
    payload_types: &PayloadTypeTable,
    receive_sets: &ReceiveSetTable,
    interner: &mut Interner,
    out: &mut ModuleTypecheck,
) {
    let fn_decl = match decl {
        DeclHead::Fn(f) => Some(f),
        DeclHead::Test(t) => t.inner_fn(),
        DeclHead::Actor(actor) => {
            check_receive_slot_uniqueness(actor, src, scope, interner, &mut out.diagnostics);
            check_receive_slots(
                actor,
                src,
                scope,
                resolved,
                signatures,
                coherence,
                trait_methods,
                const_eval,
                field_types,
                payload_types,
                receive_sets,
                interner,
                out,
            );
            check_actor_slots(
                actor,
                src,
                scope,
                resolved,
                signatures,
                coherence,
                trait_methods,
                const_eval,
                field_types,
                payload_types,
                receive_sets,
                interner,
                out,
            );
            None
        }
        DeclHead::Impl(impl_decl) => {
            check_impl_methods(
                impl_decl,
                src,
                scope,
                resolved,
                signatures,
                coherence,
                trait_methods,
                const_eval,
                field_types,
                payload_types,
                receive_sets,
                interner,
                out,
            );
            None
        }
        DeclHead::Const(_)
        | DeclHead::Record(_)
        | DeclHead::Data(_)
        | DeclHead::Newtype(_)
        | DeclHead::TypeAlias(_)
        | DeclHead::Trait(_) => None,
    };
    if let Some(f) = fn_decl {
        check_one_fn(
            f,
            src,
            scope,
            resolved,
            signatures,
            coherence,
            trait_methods,
            const_eval,
            field_types,
            payload_types,
            receive_sets,
            interner,
            out,
        );
    }
}

/// Type-check one fn declaration's body, located by its `FnId` through the
/// resolver's `bodies_by_fn` map. A decl the resolver never bound (no scope
/// entry, no body, no lifted signature) is skipped — it was already diagnosed
/// upstream.
#[allow(clippy::too_many_arguments)]
fn check_one_fn(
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
    receive_sets: &ReceiveSetTable,
    interner: &mut Interner,
    out: &mut ModuleTypecheck,
) {
    // A header-only declaration has no body to check; `check_fn_by_id` skips it.
    let Some(name) = fn_decl.name() else { return };
    let sym = interner.intern(name.text(src));
    let Some(entry) = scope.lookup(sym) else {
        return;
    };
    let ck_hir::ItemRef::Fn(id) = entry.item else {
        return;
    };
    check_fn_by_id(
        id,
        fn_decl,
        src,
        scope,
        resolved,
        signatures,
        coherence,
        trait_methods,
        const_eval,
        field_types,
        payload_types,
        receive_sets,
        &[],
        interner,
        out,
    );
}

/// Type-check every fn-shaped slot body of one `actor` (the slot-fn law). Each
/// `fn spawn` / `fn despawn` / `fn http` is located by the `FnId` N1 minted for
/// it (keyed by the slot name span, `slot_fn`) and checked through
/// [`check_fn_by_id`] against its own lifted signature — the same path a
/// top-level fn and an impl method take. (`receive` slots type through
/// [`check_receive_slots`], not here.)
#[allow(clippy::too_many_arguments)]
fn check_actor_slots(
    actor: ck_syntax::ActorDecl<'_>,
    src: &str,
    scope: &ModuleScope,
    resolved: &ResolvedModule,
    signatures: &SignatureTable,
    coherence: &ProjectCoherenceTable,
    trait_methods: &TraitMethodTable,
    const_eval: &ConstEvalBodies,
    field_types: &FieldTypeTable,
    payload_types: &PayloadTypeTable,
    receive_sets: &ReceiveSetTable,
    interner: &mut Interner,
    out: &mut ModuleTypecheck,
) {
    // Owner 2026-07-21: every fn-shaped slot body reads the actor's `state`
    // fields by bare name and mutates them with `with mut`, so seed each field's
    // declared type + mutable-target membership before the walk (as the receive
    // path does). Same seeds `check_receive_slots` builds.
    let state_seeds = crate::actor_state_seeds(actor, src, scope, interner);
    let slots = actor
        .spawn_slots(src)
        .chain(actor.despawn_slots(src))
        .chain(actor.http_slots(src));
    for slot in slots {
        let Some(name) = slot.name() else { continue };
        let Some(id) = interner.slot_fn(name.span) else {
            continue;
        };
        check_fn_by_id(
            id,
            slot.as_fn_decl(),
            src,
            scope,
            resolved,
            signatures,
            coherence,
            trait_methods,
            const_eval,
            field_types,
            payload_types,
            receive_sets,
            &state_seeds,
            interner,
            out,
        );
    }
}

/// Type-check every method body of one `impl` block (T-1b). Each is located by
/// the `FnId` N1 minted for it (keyed by the method name span) and checked
/// through [`check_fn_by_id`] against its own lifted signature — the same path
/// a top-level fn takes, so an erroneous impl body diagnoses like any other.
#[allow(clippy::too_many_arguments)]
fn check_impl_methods(
    impl_decl: ck_syntax::ImplDecl<'_>,
    src: &str,
    scope: &ModuleScope,
    resolved: &ResolvedModule,
    signatures: &SignatureTable,
    coherence: &ProjectCoherenceTable,
    trait_methods: &TraitMethodTable,
    const_eval: &ConstEvalBodies,
    field_types: &FieldTypeTable,
    payload_types: &PayloadTypeTable,
    receive_sets: &ReceiveSetTable,
    interner: &mut Interner,
    out: &mut ModuleTypecheck,
) {
    for method in impl_decl.methods() {
        let Some(name) = method.name() else { continue };
        let Some(id) = interner.impl_method_fn(name.span) else {
            continue;
        };
        check_fn_by_id(
            id,
            method,
            src,
            scope,
            resolved,
            signatures,
            coherence,
            trait_methods,
            const_eval,
            field_types,
            payload_types,
            receive_sets,
            &[],
            interner,
            out,
        );
    }
}

/// Type-check one fn declaration's body under an already-resolved [`FnId`] —
/// the by-id core of [`check_one_fn`]. A top-level fn resolves its `id` by name
/// through the module scope; an `impl` method (T-1b) through the span-keyed
/// table N1 minted; both locate the body through `bodies_by_fn` and check it
/// against its lifted signature identically from here.
#[allow(clippy::too_many_arguments)]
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
    receive_sets: &ReceiveSetTable,
    state_seeds: &[(ck_span::Span, crate::Ty)],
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
    let results = crate::check::check_fn_body_seeded(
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
        receive_sets,
        state_seeds,
        src,
        scope,
        interner,
        &mut out.diagnostics,
    );
    out.bodies.push(results);
}

/// Type-check each `receive<T>` slot body of one actor (`MA2c`): pair the slot
/// with its resolved body through the span-keyed `slot_bodies` side-channel,
/// lift the slot's declared message type, and run the seeded-binder walk
/// ([`check_receive_body`]). A slot the resolver never paired (malformed,
/// already diagnosed upstream) is skipped.
#[allow(clippy::too_many_arguments)]
// Reason: the same project-global caches `check_one_fn` threads.
fn check_receive_slots(
    actor: ActorDecl<'_>,
    src: &str,
    scope: &ModuleScope,
    resolved: &ResolvedModule,
    signatures: &SignatureTable,
    coherence: &ProjectCoherenceTable,
    trait_methods: &TraitMethodTable,
    const_eval: &ConstEvalBodies,
    field_types: &FieldTypeTable,
    payload_types: &PayloadTypeTable,
    receive_sets: &ReceiveSetTable,
    interner: &mut Interner,
    out: &mut ModuleTypecheck,
) {
    // MA3c-2a: the actor's state-field declared types, seeded so bare
    // state reads inside the body synthesize their manifest types.
    let state_seeds = crate::actor_state_seeds(actor, src, scope, interner);
    for slot in actor.receive_slots() {
        let Some(body_node) = slot.body() else {
            continue;
        };
        let Some(resolved_body) = resolved.slot_bodies.get(&body_node.span) else {
            continue;
        };
        let (message_ty, _) = receive_message_ty(slot, src, scope, interner);
        let hir = lower_body(body_node, resolved_body, src, interner);
        let results = check_receive_body(
            &hir,
            Some(body_node),
            slot.pattern(),
            message_ty,
            resolved_body,
            &state_seeds,
            signatures,
            coherence,
            trait_methods,
            const_eval,
            field_types,
            payload_types,
            receive_sets,
            src,
            scope,
            interner,
            &mut out.diagnostics,
        );
        out.bodies.push(results);
    }
}

/// TY8 E0724: scan every `fn` declaration's declared return type for an
/// `AssertViolation` tag in its `or`-surface and diagnose it. Iterates all fn
/// declarations (header-only included), independent of the body-checking
/// cursor — the exclusion is a property of the *signature*, not the body.
fn check_assert_violation_surfaces(
    tree: &SyntaxNode,
    src: &str,
    scope: &ModuleScope,
    signatures: &SignatureTable,
    interner: &mut Interner,
    out: &mut ModuleTypecheck,
) {
    for node in child_nodes(tree) {
        let Some(decl) = DeclHead::from_node(node) else {
            continue;
        };
        let fn_decl = match decl {
            DeclHead::Fn(f) => f,
            DeclHead::Test(t) => match t.inner_fn() {
                Some(inner) => inner,
                None => continue,
            },
            _ => continue,
        };
        // A fn with no explicit `-> Ret` returns `Unit` — no surface to check.
        let Some(ret_type) = fn_decl.return_type() else {
            continue;
        };
        let Some(name) = fn_decl.name() else { continue };
        let sym = interner.intern(name.text(src));
        let Some(entry) = scope.lookup(sym) else {
            continue;
        };
        let ck_hir::ItemRef::Fn(id) = entry.item else {
            continue;
        };
        let Some(signature) = signatures.fn_signature(id) else {
            continue;
        };
        if crate::check_util::surface_names_assert_violation(&signature.ret, interner) {
            out.diagnostics
                .push(crate::diag::e0724(ret_type.node().span));
        }
    }
}
