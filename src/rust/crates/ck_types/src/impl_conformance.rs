//! The **impl-vs-trait signature conformance** check (T-1b completion, debt #36).
//!
//! T-1b typechecks an `impl` method's body against its **own** lifted signature.
//! Nothing else verifies that the method the impl *claims* to implement has the
//! shape the trait declared: an `impl Add<u8, u8, u8> { fn add(a: u8) -> u8 }`
//! (wrong arity) or `{ fn add(a: u8, b: u8) -> Bool }` (wrong return) would type-
//! check its body cleanly and register a coherence row, silently diverging from
//! the trait. This pass closes that hole: for every impl method, it compares the
//! method's lifted signature against the trait method's declared signature, read
//! **under the impl head's type-argument substitution** (`plan_traits §1a`).
//!
//! The substitution binds the trait's type parameters (`<A, B, R>` for
//! `Add<A, B, R>`) positionally to the impl head's type arguments (`[u8, u8, u8]`
//! for `impl Add<u8, u8, u8>`), so a trait method's `-> R` is compared against
//! the concrete `u8` the impl pins. **Const-parameter binders are substituted,
//! never rejected**: an `impl Equals<String<n>>` binds `T = String<n>`, and the
//! comparison absorbs the symbolic / fail-soft positions (`String<n>`'s `n`, a
//! bare `String` head, an output-only var) as wildcards — only a **concrete**
//! nominal divergence (arity, `u16` vs `u8`, `Bool` vs `u8`) is diagnosed.

use std::collections::HashMap;

use ck_diag::Diagnostic;
use ck_hir::{FnId, Interner, ModuleScope};
use ck_resolve::ProjectModuleTable;
use ck_span::Span;
use ck_syntax::{DeclHead, ImplDecl, child_nodes};

use crate::Ty;
use crate::coherence::lookup_trait;
use crate::diag::{e0751_arity, e0751_param, e0751_return};
use crate::instantiate::subst_vars;
use crate::lift::{GlyphMethods, lift_impl_head_arg};
use crate::signature::{ParsedModule, SignatureTable};
use crate::trait_methods::{TraitMethodSig, TraitMethodTable};

/// Walk every page's top-level `impl` declarations and diagnose any method whose
/// signature does not conform to the trait's declaration under the impl head's
/// type-argument substitution (**E0751**). Sibling of the other project-global
/// passes: run after [`lift_signatures`](crate::lift_signatures) (for the impl
/// methods' own sigs) and [`build_trait_methods`](crate::build_trait_methods)
/// (for the trait method sigs it compares against).
///
/// `literal_captures` maps a `Literal` claim's `from_literal` [`FnId`] to the
/// per-claim SYNTHESIZED captures record (settled by the driver's `LiteralClaims`
/// pass from the pattern via the CkLang matcher). For such a method the trait's
/// `Captures` placeholder param is replaced by the synthesized record before
/// comparison (`plan_literals` §3, the E0751 reconciliation) — so an impl whose
/// spelled `from_literal` param matches the pattern's captures passes, and a
/// mismatch is a precise E0751. Empty for every non-`Literal` impl, which keeps
/// the check strict everywhere else.
#[must_use]
pub fn check_impl_conformance<'a, S: std::hash::BuildHasher>(
    pages: impl IntoIterator<Item = ParsedModule<'a>>,
    project: &ProjectModuleTable,
    signatures: &SignatureTable,
    trait_methods: &TraitMethodTable,
    interner: &mut Interner,
    glyph_methods: GlyphMethods<'_>,
    literal_captures: &HashMap<FnId, Ty, S>,
) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    for page in pages {
        let Some(scope) = project.scope(page.module) else {
            continue;
        };
        for node in child_nodes(page.tree) {
            if let Some(DeclHead::Impl(impl_decl)) = DeclHead::from_node(node) {
                check_one_impl(
                    impl_decl,
                    page.src,
                    scope,
                    signatures,
                    trait_methods,
                    interner,
                    glyph_methods,
                    literal_captures,
                    &mut diagnostics,
                );
            }
        }
    }
    diagnostics
}

/// Compare every method of one `impl` block against its trait's declaration.
/// Fail-soft: an impl whose trait head does not resolve, or a trait with no
/// declared methods (field-only), contributes nothing.
#[allow(clippy::too_many_arguments)]
// Reason: the per-impl comparison threads the decl, its source/scope, the two
// project tables (signatures, trait methods), the glyph map, the literal
// captures, the interner, and the sink through one entry point.
fn check_one_impl<S: std::hash::BuildHasher>(
    impl_decl: ImplDecl<'_>,
    src: &str,
    scope: &ModuleScope,
    signatures: &SignatureTable,
    trait_methods: &TraitMethodTable,
    interner: &mut Interner,
    glyph_methods: GlyphMethods<'_>,
    literal_captures: &HashMap<FnId, Ty, S>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let Some(trait_tok) = impl_decl.trait_name() else {
        return;
    };
    let Some(trait_id) = lookup_trait(trait_tok, src, scope, interner) else {
        return;
    };
    let trait_sigs = trait_methods.methods_of(trait_id).to_vec();
    if trait_sigs.is_empty() {
        return;
    }
    // The impl head's type arguments, in declaration order (`[u8, u8, u8]` for
    // `impl Add<u8, u8, u8>`), lifted the SAME way the coherence pass lifts them
    // — const-parameter binders become symbolic `Ty::Value`s and an `impl<T>`
    // binder its `Ty::Var`, both absorbed by the conformance comparison rather
    // than rejected.
    let mut next_var = 0;
    let binders = crate::lift::decl_binders(impl_decl.node(), src, scope, interner, &mut next_var);
    let type_args: Vec<Ty> = impl_decl
        .type_args()
        .map(|tref| lift_impl_head_arg(tref, glyph_methods, src, scope, interner, &binders))
        .collect();
    for method in impl_decl.methods() {
        let Some(name_tok) = method.name() else {
            continue;
        };
        let name_sym = interner.intern(name_tok.text(src));
        let Some(fn_id) = interner.impl_method_fn(name_tok.span) else {
            continue;
        };
        let Some(sig) = signatures.fn_signature(fn_id) else {
            continue;
        };
        // The trait method of this name — none means the impl declares a method
        // the trait does not (a completeness concern, not this check's).
        let Some(trait_sig) = trait_sigs.iter().find(|m| m.name == name_sym) else {
            continue;
        };
        let method_name = interner.resolve(name_sym).to_owned();
        compare_method(
            &method_name,
            method,
            sig,
            trait_sig,
            &type_args,
            literal_captures.get(&fn_id),
            name_tok.span,
            interner,
            diagnostics,
        );
    }
}

/// Compare one impl method's lifted signature (`sig`) against its trait
/// declaration (`trait_sig`), substituting the impl head's `type_args` for the
/// trait's type-parameter vars. Emits at most one E0751 per method: arity first,
/// then the first non-conforming parameter, then the return type.
/// The trait method's expected parameter types + return type under the impl
/// head's positional type-argument substitution (`Add<A,B,R>` at
/// `impl Add<u8,u8,u8>` maps `A,B,R → u8`). When `synthesized_captures` is set
/// (a `Literal` claim's `from_literal`), the per-claim captures record the settle
/// pass synthesized from the pattern replaces the (single) `Captures`-placeholder
/// param — the E0751 reconciliation (`plan_literals` §3), so the impl's spelled
/// param is compared against the pattern's real captures, not the opaque slot.
fn expected_signature(
    trait_sig: &TraitMethodSig,
    type_args: &[Ty],
    synthesized_captures: Option<&Ty>,
) -> (Vec<Ty>, Ty) {
    let subst: Vec<(crate::TypeVarId, Ty)> = trait_sig
        .type_param_vars
        .iter()
        .copied()
        .zip(type_args.iter().cloned())
        .collect();
    let mut params: Vec<Ty> = trait_sig
        .params
        .iter()
        .map(|p| subst_vars(p, &subst))
        .collect();
    if let Some(captures) = synthesized_captures
        && let Some(first) = params.first_mut()
    {
        *first = captures.clone();
    }
    (params, subst_vars(&trait_sig.ret, &subst))
}

#[allow(clippy::too_many_arguments)]
// Reason: a method comparison needs both sides' full identity — the impl
// decl with its lifted signature, the trait signature with its type args and
// synthesized captures — plus the blame span, the interner, and the sink.
fn compare_method(
    method_name: &str,
    method: ck_syntax::FnDecl<'_>,
    sig: &crate::signature::FnSignature,
    trait_sig: &TraitMethodSig,
    type_args: &[Ty],
    synthesized_captures: Option<&Ty>,
    name_span: Span,
    interner: &Interner,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let (expected_params, expected_ret) =
        expected_signature(trait_sig, type_args, synthesized_captures);

    if expected_params.len() != sig.params.len() {
        diagnostics.push(e0751_arity(
            method_name,
            expected_params.len(),
            sig.params.len(),
            name_span,
            trait_sig.name_span,
        ));
        return;
    }
    // Parameter spans, in source order, so a mismatch underlines the offending
    // parameter's type (fallback: the method name).
    let param_spans: Vec<Span> = method
        .params()
        .map(|p| {
            p.ty()
                .map(|t| t.node().span)
                .or_else(|| p.name().map(|n| n.span))
                .unwrap_or(name_span)
        })
        .collect();
    for (i, (expected, actual)) in expected_params.iter().zip(&sig.params).enumerate() {
        if !conforms(expected, actual) {
            let primary = param_spans.get(i).copied().unwrap_or(name_span);
            diagnostics.push(e0751_param(
                method_name,
                i,
                actual,
                expected,
                primary,
                trait_sig.name_span,
                interner,
            ));
            return;
        }
    }
    if !conforms(&expected_ret, &sig.ret) {
        let primary = method.return_type().map_or(name_span, |t| t.node().span);
        diagnostics.push(e0751_return(
            method_name,
            &sig.ret,
            &expected_ret,
            primary,
            trait_sig.name_span,
            interner,
        ));
    }
}

/// Whether `actual` conforms to the trait-declared `expected` type. Structural
/// equality with three wildcards absorbed at **any** depth, so a binder-generic
/// or fail-soft position never false-positives:
///
/// - a fail-soft [`Ty::Unknown`] on either side (the absorbing invariant);
/// - a [`Ty::Var`] on either side (an output-only trait param the impl head did
///   not pin, or the impl method's own generic — never a concrete divergence);
/// - a [`Ty::Value`] on either side (a const-parameter binder — `String<n>`'s
///   `n` — is substituted, not compared for equality; §1a).
///
/// For nominals, the head [`TypeId`]s must match; type arguments are compared
/// pairwise **only when both sides carry them** — a bare generic head (`String`
/// vs the head's `String<n>`) is the lawful method spelling and conforms. This
/// catches the real divergences the check targets (wrong arity handled by the
/// caller; `u16` vs `u8`; `Bool` vs `u8`; `List<u16>` vs `List<u8>`) while
/// admitting every legal binder/fail-soft shape.
fn conforms(expected: &Ty, actual: &Ty) -> bool {
    match (expected, actual) {
        // The three absorbed wildcards, at any depth: a fail-soft `Unknown`, an
        // unbound type `Var` (an output-only trait param, or the impl method's
        // own generic), and a `Value` const-parameter binder (`String<n>`'s `n`
        // — substituted, not equated). Any on EITHER side conforms.
        (Ty::Unknown | Ty::Var(_) | Ty::Value { .. }, _)
        | (_, Ty::Unknown | Ty::Var(_) | Ty::Value { .. }) => true,
        (Ty::Nominal { id: a, args: aa }, Ty::Nominal { id: b, args: bb }) => {
            a == b
                && (aa.is_empty()
                    || bb.is_empty()
                    || (aa.len() == bb.len() && aa.iter().zip(bb).all(|(x, y)| conforms(x, y))))
        }
        (Ty::Tuple(a), Ty::Tuple(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(x, y)| conforms(x, y))
        }
        (Ty::NamedTuple(a), Ty::NamedTuple(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|((_, x), (_, y))| conforms(x, y))
        }
        (
            Ty::Fn {
                params: pa,
                ret: ra,
            },
            Ty::Fn {
                params: pb,
                ret: rb,
            },
        ) => {
            pa.len() == pb.len()
                && pa.iter().zip(pb).all(|(x, y)| conforms(x, y))
                && conforms(ra, rb)
        }
        (Ty::Union(a), Ty::Union(b)) => {
            a.len() == b.len() && a.iter().all(|m| b.iter().any(|n| conforms(m, n)))
        }
        _ => expected == actual,
    }
}
