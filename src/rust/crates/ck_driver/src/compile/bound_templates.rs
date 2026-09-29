//! Which `fn`s are **bound templates** (`docs/05-control.md` ruling 3).
//!
//! A `fn` that leaves a parameter's bound off (`xs: List<byte>`) is one copy
//! for every bound, until its body needs the number. A body that reads
//! `xs.size` off such a parameter is a template: the number is the caller's,
//! so LC6 stamps one copy per distinct argument type
//! ([`super::mono::stamps_for_body`]). So is a body that hands the parameter on
//! to another template, because inside each of its copies the argument is
//! sized and the inner call can be stamped from it.
//!
//! A `fn` whose signature reads a bound off a parameter (`fn read(path:
//! String<64>, bytes: Size) -> List<byte, bytes>`, `fn dot(a: List<Int>, b:
//! List<Int, a.size>)`, `docs/05-control.md`) is a template by its signature
//! alone: its types hold the caller's number. Its stamp is keyed by the
//! argument types at its bound-free parameters and by the value of each `Size`
//! parameter it names ([`TemplateKey`]).
//!
//! The answer is a whole-closure fact, settled once beside the other type
//! tables: every caller consults it and no callee body is in hand at the call
//! site. Only a `fn` whose signature has a bound-free parameter is checked
//! again here, so a closure with none pays one signature scan.

use std::collections::{HashMap, HashSet};

use ck_hir::{ExprKind, FnId, Interner, ItemRef, Resolution};
use ck_load::LoadedProject;
use ck_resolve::{LinkedProject, ProjectEffectTable, lower_body, resolve_module_bodies};
use ck_types::{BoundRead, ParamBound, TypeckResults, bound_free_slots};

use super::{Tables, typecheck};

/// Every bound template in the closure, mapped to what its stamps are keyed
/// by.
pub(crate) type BoundTemplates = HashMap<FnId, TemplateKey>;

/// What one bound template's stamp is keyed by, after its turbofish pins.
#[derive(Clone, Debug, Default)]
pub(crate) struct TemplateKey {
    /// The positions of its bound-free parameters: the argument type at each.
    pub(crate) bound_free: Vec<usize>,
    /// The `Size` parameters its signature bounds a type by: the value each
    /// call supplies (`TypeckResults::param_bound_args`).
    pub(crate) sizes: Vec<ParamBound>,
}

/// One `fn` with a bound-free parameter, or a signature that reads a bound
/// off a parameter, as its body was checked.
struct Candidate {
    id: FnId,
    params: Vec<usize>,
    /// The `Size` parameters its signature bounds a type by.
    sizes: Vec<ParamBound>,
    /// Its signature reads a bound off a parameter: a template whatever the
    /// body does.
    by_signature: bool,
    /// Its body reads a bound off one of those parameters.
    reads: bool,
    /// The `fn`s it passes a bound-free value to.
    passes_to: Vec<FnId>,
}

/// Settle [`BoundTemplates`] over the loaded closure against the finished
/// `tables`: collect each candidate, then close the "passes to a template"
/// relation to its fixpoint.
pub(super) fn find_bound_templates(
    loaded: &LoadedProject,
    linked: &LinkedProject,
    effects: &ProjectEffectTable,
    tables: &Tables,
    interner: &mut Interner,
) -> BoundTemplates {
    let candidates = collect_candidates(loaded, linked, effects, tables, interner);
    let mut templates: HashSet<FnId> = candidates
        .iter()
        .filter(|c| c.reads || c.by_signature)
        .map(|c| c.id)
        .collect();
    loop {
        let before = templates.len();
        for c in &candidates {
            if c.passes_to.iter().any(|g| templates.contains(g)) {
                templates.insert(c.id);
            }
        }
        if templates.len() == before {
            break;
        }
    }
    candidates
        .into_iter()
        .filter(|c| templates.contains(&c.id))
        .map(|c| {
            let key = TemplateKey {
                bound_free: c.params,
                sizes: c.sizes,
            };
            (c.id, key)
        })
        .collect()
}

/// Every `fn` in the closure whose signature leaves a parameter's bound off,
/// with its body re-checked against `tables` (diagnostics were already
/// reported, or belong to the stdlib's own trap file).
fn collect_candidates(
    loaded: &LoadedProject,
    linked: &LinkedProject,
    effects: &ProjectEffectTable,
    tables: &Tables,
    interner: &mut Interner,
) -> Vec<Candidate> {
    let mut out = Vec::new();
    for f in loaded.module_files() {
        let Some(module) = f
            .module_name()
            .and_then(|m| linked.modules.module(interner.intern(m)))
        else {
            continue;
        };
        let Some(scope) = linked.modules.scope(module) else {
            continue;
        };
        let mut resolved = None;
        for m in ck_resolve::module_fns(&f.tree, &f.src, scope, interner) {
            let params = bound_free_params(tables, m.id, interner);
            let named = tables
                .signatures
                .fn_signature(m.id)
                .map(ck_types::FnSignature::named_bounds)
                .unwrap_or_default();
            if params.is_empty() && named.is_empty() {
                continue;
            }
            let resolved = resolved.get_or_insert_with(|| {
                resolve_module_bodies(&f.tree, &f.src, scope, &linked.modules, effects, interner)
            });
            let (Some(&idx), Some(body_node)) = (resolved.bodies_by_fn.get(&m.id), m.decl.body())
            else {
                continue;
            };
            let body = &resolved.bodies[idx];
            let hir = lower_body(body_node, body, &f.src, interner);
            let types =
                typecheck::fn_body_types(m.decl, &hir, body, m.id, tables, &f.src, scope, interner);
            out.push(Candidate {
                id: m.id,
                params,
                by_signature: !named.is_empty(),
                sizes: named.into_iter().filter(|b| b.field.is_none()).collect(),
                // A read off a bound-free parameter, in a value or in a type
                // (`let ys: List<byte, xs.size>`), is the caller's number.
                reads: types
                    .bound_reads
                    .values()
                    .any(|r| matches!(r, BoundRead::Param { .. } | BoundRead::Sig(_)))
                    || types.locals.values().any(ck_types::names_a_param_bound),
                passes_to: bound_free_callees(&hir, &types, interner),
            });
        }
    }
    out
}

/// The positions of `fn_id`'s bound-free parameters.
fn bound_free_params(tables: &Tables, fn_id: FnId, interner: &Interner) -> Vec<usize> {
    tables
        .signatures
        .fn_signature(fn_id)
        .map(|sig| {
            sig.params
                .iter()
                .enumerate()
                .filter(|(_, p)| !bound_free_slots(p, interner).is_empty())
                .map(|(i, _)| i)
                .collect()
        })
        .unwrap_or_default()
}

/// The `fn`s this body calls with a bound-free argument.
fn bound_free_callees(hir: &ck_hir::Body, types: &TypeckResults, interner: &Interner) -> Vec<FnId> {
    hir.iter()
        .filter_map(|e| match &e.kind {
            ExprKind::Call { callee, args } => match hir.expr(*callee).kind {
                ExprKind::Ref(Resolution::Item(ItemRef::Fn(g)))
                    if args.iter().any(|a| {
                        types
                            .types
                            .get(a)
                            .is_some_and(|t| !bound_free_slots(t, interner).is_empty())
                    }) =>
                {
                    Some(g)
                }
                _ => None,
            },
            _ => None,
        })
        .collect()
}
