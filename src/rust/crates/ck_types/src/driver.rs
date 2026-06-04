//! Per-module orchestration — pair every `fn` declaration with its resolved
//! body, lower it, and type-check it. The fixture harness (`ck_cktest`) calls
//! [`type_check_module`] once per page after [`lift_signatures`] has built
//! the project-global cache. Diagnostics flow back into the harness so the
//! `# expected: diagnostics` section sees the new E07xx codes.
//!
//! N6 already locked the body-iteration order: `ck_resolve::resolve_module_bodies`
//! walks `child_nodes(root)` and pushes one body per `Fn` / `Test::inner_fn` /
//! `Const` declaration (in that source order), plus extra bodies for actors and
//! effect-test-blocks. TY2 walks in the same order and only type-checks the
//! `Fn`-shaped entries — the four gating fixtures cover that surface entirely,
//! and the spec's "what's open" list defers consts / actors / op signatures
//! to a later slice.

use ck_diag::Diagnostic;
use ck_hir::{Interner, ModuleScope};
use ck_resolve::{ResolvedModule, lower_body};
use ck_syntax::{DeclHead, FnDecl, SyntaxNode, child_nodes};

use crate::check::{TypeckResults, check_fn_body};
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

/// Type-check every `fn` body declared in `tree` against `signatures`. The
/// `resolved` module supplies one [`ck_resolve::ResolvedBody`] per `Fn` /
/// `Test` / `Const` decl in source order — the walk consumes them in lockstep
/// (skipping non-fn slots) so the body indexing stays correct without a
/// separate `FnId → BodyIdx` table.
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
        field_types,
        payload_types,
        interner,
        &mut out,
    );

    out
}

/// Walk the module's top-level declarations in source order, type-checking each
/// `fn` / `test fn` body against its lifted signature and advancing the
/// resolver's body cursor in lockstep (skipping non-fn slots). Extracted from
/// [`type_check_module`] so that orchestrator stays under the R4 function cap.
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
    field_types: &FieldTypeTable,
    payload_types: &PayloadTypeTable,
    interner: &mut Interner,
    out: &mut ModuleTypecheck,
) {
    let mut body_idx = 0usize;
    for node in child_nodes(tree) {
        let Some(decl) = DeclHead::from_node(node) else {
            continue;
        };
        match decl {
            DeclHead::Fn(f) => {
                check_one_fn(
                    f, body_idx, src, scope, resolved, signatures, coherence, trait_methods,
                    field_types, payload_types, interner, out,
                );
                body_idx += 1;
            }
            DeclHead::Test(t) => {
                if let Some(inner) = t.inner_fn() {
                    check_one_fn(
                        inner, body_idx, src, scope, resolved, signatures, coherence,
                        trait_methods, field_types, payload_types, interner, out,
                    );
                }
                body_idx += 1;
            }
            // Const initializers still consume a body slot in `resolved`;
            // TY2 does not type-check them today (the const annotation lift
            // is deferred — see TY2's "what's open" entry).
            DeclHead::Const(_) => {
                body_idx += 1;
            }
            // Records and `data` declarations have no resolved body slot; an
            // actor pushes per-slot bodies of its own (state field initializers,
            // root consts, slot fns), in a count this slim driver does not yet
            // track. None of the three contribute to TY2's gating fixtures, so
            // the cursor stays correct as long as a fixture does not mix actors
            // with fns. A later slice (TY2-actor-extension) lands the per-slot
            // pairing.
            DeclHead::Record(_)
            | DeclHead::Data(_)
            | DeclHead::Actor(_)
            | DeclHead::Newtype(_)
            | DeclHead::TypeAlias(_)
            // A `trait` has no fn body; an `impl`'s method bodies are a later
            // TY4 slice. Neither consumes a body slot in this driver.
            | DeclHead::Trait(_)
            | DeclHead::Impl(_) => {}
        }
    }
}

/// Type-check one fn declaration whose body sits at `resolved.bodies[body_idx]`.
/// Out-of-range indices (the body cursor outran the resolver's vector) are
/// skipped silently — the resolver already diagnosed whatever caused the
/// mismatch.
#[allow(clippy::too_many_arguments)]
fn check_one_fn(
    fn_decl: FnDecl<'_>,
    body_idx: usize,
    src: &str,
    scope: &ModuleScope,
    resolved: &ResolvedModule,
    signatures: &SignatureTable,
    coherence: &ProjectCoherenceTable,
    trait_methods: &TraitMethodTable,
    field_types: &FieldTypeTable,
    payload_types: &PayloadTypeTable,
    interner: &mut Interner,
    out: &mut ModuleTypecheck,
) {
    let Some(resolved_body) = resolved.bodies.get(body_idx) else {
        return;
    };
    let Some(body_node) = fn_decl.body() else {
        // A header-only declaration has no body to check. (Header-impl pairing
        // is the linker's job; here we just skip the no-body case.)
        return;
    };
    let body = lower_body(body_node, resolved_body, src, interner);
    let Some(name) = fn_decl.name() else { return };
    let sym = interner.intern(name.text(src));
    let Some(entry) = scope.lookup(sym) else {
        return;
    };
    let ck_hir::ItemRef::Fn(id) = entry.item else {
        return;
    };
    let Some(signature) = signatures.fn_signature(id) else {
        return;
    };
    // Clone the signature so the borrow checker is happy: `check_fn_body`
    // takes `&mut interner`, which would conflict with `&Interner` held inside
    // `signatures`. The signature is tiny (a Vec<Ty> + Ty), so the clone cost
    // is negligible compared to the body walk.
    let signature_owned = signature.clone();
    let results = check_fn_body(
        fn_decl,
        &body,
        resolved_body,
        &signature_owned,
        signatures,
        coherence,
        trait_methods,
        field_types,
        payload_types,
        src,
        scope,
        interner,
        &mut out.diagnostics,
    );
    out.bodies.push(results);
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
