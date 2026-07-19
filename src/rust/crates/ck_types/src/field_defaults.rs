//! TY6 field-`= default` type-checking — the synthesis side of the construction
//! surface's defaults (`docs/impl/type-system/TY6-construction-and-projection.md`
//! · field defaults, `records.md` · field defaults).
//!
//! A `record` field (and an actor `state` field) may declare a `= default`
//! value. The resolver lowered each into a self-contained body, keyed by the
//! default expression's span in [`ResolvedModule::field_defaults`] (the
//! const-initializer pattern). This pass pairs each default with its field's
//! declared type and asserts the default is assignable to it (synthesize +
//! `assignable`, E0702 on a mismatch — see [`type_one_default`]). It is
//! span-keyed, so it runs independently of the fragile source-order `bodies`
//! cursor the fn walk uses.
//!
//! The *presence* of a default (suppressing the missing-field diagnostic E0716)
//! is handled separately, in [`crate::construct`], off the `has_default` flag
//! N1 set on each [`ck_hir::FieldData`]. This pass only types the default's
//! value.

use ck_resolve::{ResolvedModule, lower_body};
use ck_span::Span;
use ck_syntax::{ActorDecl, DeclHead, RecordDecl, SyntaxNode, child_nodes};

use crate::check::Walker;
use crate::coherence::ProjectCoherenceTable;
use crate::diag::e0702;
use crate::field_access::{field_type_of_id, record_field_id};
use crate::fields::FieldTypeTable;
use crate::lift::lift_type_ref;
use crate::payload::PayloadTypeTable;
use crate::receive_set::ReceiveSetTable;
use crate::signature::SignatureTable;
use crate::spawn_sig::SpawnSigTable;
use crate::trait_methods::TraitMethodTable;
use crate::{ModuleTypecheck, Ty, assignable};

/// Type-check every `record` and actor-`state` field default in `tree`. Pushes
/// any boundary-mismatch diagnostics (E0702) into `out`.
#[allow(clippy::too_many_arguments)]
// Reason: the default walk reuses the full body-walker via `check_field_default`,
// which consults every project-global cache; bundling them would only move the
// unpacking inward (same rationale as the fn driver).
pub fn check_field_defaults(
    tree: &SyntaxNode,
    src: &str,
    scope: &ck_hir::ModuleScope,
    resolved: &ResolvedModule,
    signatures: &SignatureTable,
    coherence: &ProjectCoherenceTable,
    trait_methods: &TraitMethodTable,
    const_eval: &crate::ConstEvalBodies,
    field_types: &FieldTypeTable,
    payload_types: &PayloadTypeTable,
    receive_sets: &ReceiveSetTable,
    spawn_sigs: &SpawnSigTable,
    interner: &mut ck_hir::Interner,
    out: &mut ModuleTypecheck,
) {
    for node in child_nodes(tree) {
        match DeclHead::from_node(node) {
            Some(DeclHead::Record(d)) => check_record_defaults(
                d,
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
                spawn_sigs,
                interner,
                out,
            ),
            Some(DeclHead::Actor(a)) => check_state_defaults(
                a,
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
                spawn_sigs,
                interner,
                out,
            ),
            _ => {}
        }
    }
}

/// Type-check each `record` field default against the field's declared type
/// (read from the project-global [`FieldTypeTable`] via the field's `FieldId`).
#[allow(clippy::too_many_arguments)]
fn check_record_defaults(
    decl: RecordDecl<'_>,
    src: &str,
    scope: &ck_hir::ModuleScope,
    resolved: &ResolvedModule,
    signatures: &SignatureTable,
    coherence: &ProjectCoherenceTable,
    trait_methods: &TraitMethodTable,
    const_eval: &crate::ConstEvalBodies,
    field_types: &FieldTypeTable,
    payload_types: &PayloadTypeTable,
    receive_sets: &ReceiveSetTable,
    spawn_sigs: &SpawnSigTable,
    interner: &mut ck_hir::Interner,
    out: &mut ModuleTypecheck,
) {
    let Some(name) = decl.name() else { return };
    let type_sym = interner.intern(name.text(src));
    let Some(entry) = scope.lookup(type_sym) else {
        return;
    };
    let ck_hir::ItemRef::Type(type_id) = entry.item else {
        return;
    };
    for field in decl.fields() {
        let Some(value) = field.value() else { continue };
        let Some(field_name) = field.name() else {
            continue;
        };
        let field_sym = interner.intern(field_name.text(src));
        // The field's declared type and declaration span (the E0702 secondary
        // "declared here" label) both come from its `FieldId`; an unknown field
        // (already diagnosed) fail-softs to `Unknown` + the field-name span.
        let (field_ty, decl_span) = record_field_id(type_id, field_sym, scope, interner).map_or(
            (Ty::Unknown, field_name.span),
            |fid| {
                (
                    field_type_of_id(fid, field_types),
                    interner.field_data(fid).span,
                )
            },
        );
        type_one_default(
            value,
            &field_ty,
            decl_span,
            resolved,
            src,
            scope,
            signatures,
            coherence,
            trait_methods,
            const_eval,
            field_types,
            payload_types,
            receive_sets,
            spawn_sigs,
            interner,
            out,
        );
    }
}

/// Type-check each actor `state` field default against the field's declared
/// type. Unlike a record field, a `state` field is not in the `FieldTypeTable`
/// (it is not a record member), so its type is lifted directly from the field's
/// annotation. A default that references actor-scope names whose types this pass
/// cannot see degrades to `Unknown` (fail-soft) — no false diagnostic.
#[allow(clippy::too_many_arguments)]
fn check_state_defaults(
    actor: ActorDecl<'_>,
    src: &str,
    scope: &ck_hir::ModuleScope,
    resolved: &ResolvedModule,
    signatures: &SignatureTable,
    coherence: &ProjectCoherenceTable,
    trait_methods: &TraitMethodTable,
    const_eval: &crate::ConstEvalBodies,
    field_types: &FieldTypeTable,
    payload_types: &PayloadTypeTable,
    receive_sets: &ReceiveSetTable,
    spawn_sigs: &SpawnSigTable,
    interner: &mut ck_hir::Interner,
    out: &mut ModuleTypecheck,
) {
    let Some(state) = actor.state_block() else {
        return;
    };
    for field in state.fields() {
        let Some(value) = field.value() else { continue };
        let field_ty = lift_type_ref(field.ty(), src, scope, interner, &[]);
        // No `FieldId` for a `state` field (not a record member); the E0702
        // secondary points at the field name token.
        let decl_span = field.name().map_or(value.span, |n| n.span);
        type_one_default(
            value,
            &field_ty,
            decl_span,
            resolved,
            src,
            scope,
            signatures,
            coherence,
            trait_methods,
            const_eval,
            field_types,
            payload_types,
            receive_sets,
            spawn_sigs,
            interner,
            out,
        );
    }
}

/// Lower one default body and assert its value is assignable to `field_ty`. A
/// span with no resolved body (a parse-recovered default the resolver skipped)
/// is silently dropped — the parser already diagnosed the malformed value.
#[allow(clippy::too_many_arguments)]
fn type_one_default(
    value: &SyntaxNode,
    field_ty: &Ty,
    decl_span: Span,
    resolved: &ResolvedModule,
    src: &str,
    scope: &ck_hir::ModuleScope,
    signatures: &SignatureTable,
    coherence: &ProjectCoherenceTable,
    trait_methods: &TraitMethodTable,
    const_eval: &crate::ConstEvalBodies,
    field_types: &FieldTypeTable,
    payload_types: &PayloadTypeTable,
    receive_sets: &ReceiveSetTable,
    spawn_sigs: &SpawnSigTable,
    interner: &mut ck_hir::Interner,
    out: &mut ModuleTypecheck,
) {
    let Some(resolved_body) = resolved.field_defaults.get(&value.span) else {
        return;
    };
    let body = lower_body(value, resolved_body, src, interner);
    // A field default is a self-contained body (no parameters, no enclosing-fn
    // generics or predicates): synthesize its root and assert it is assignable
    // to `field_ty`. A mismatch is the field-value boundary failure **E0702**
    // (the code a wrong-typed value in a record *literal* fires — see
    // `crate::construct`), not the return-position E0722, because a default
    // fills a field slot, it does not return from a body. Primary on the default
    // expression, secondary on the field declaration. The walker's return-surface
    // is `Unknown` (a `return` cannot appear in a field initializer; `assignable`
    // absorbs it), so no E0722 / E0723 can fire from this path.
    // A field `= default` initializer is a self-contained const-initializer; a
    // size-generic operator fold never arises here, so an empty const-eval
    // provider suffices (a `++` would fail soft, not miscompute).
    let mut cx = Walker::new(
        &body,
        Some(value),
        resolved_body,
        signatures,
        coherence,
        trait_methods,
        const_eval,
        field_types,
        payload_types,
        receive_sets,
        spawn_sigs,
        scope,
        &[],
        &[],
        Ty::Unknown,
        value.span,
        src,
        interner,
        &mut out.diagnostics,
    );
    let value_ty = cx.synth(body.root());
    if !assignable(&value_ty, field_ty) {
        let diag = e0702(&value_ty, field_ty, value.span, decl_span, cx.interner);
        cx.diagnostics.push(diag);
    }
}
