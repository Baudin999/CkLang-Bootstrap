//! Effect-mock resolution + lowering (slice **E2**) — the driver half of routing
//! a test's effect-parameter operations to the bundled `test { }` mock.
//!
//! When a `test fn t(b: Beacon)` names an effect as a parameter, the ops the
//! test (transitively) calls on that effect must dispatch to the effect's
//! bundled `test { }` mock, not to a production provider — compile-time DI for
//! tests (`docs/impl/runtime/R6-mocked-effects.md`; `docs/effects.md` "Mocks as
//! parameters"). This module reads those parameter effects, resolves each
//! effect's mock op fns (via [`ck_resolve::resolve_effect_mock_op_bodies`] — the
//! DI *algorithm* stays in the driver, only *resolution* is `ck_resolve`'s), and
//! lowers each op fn to a codegen user fn paired with an `OpId → FnId` binding.
//! The driver hands the binding to [`crate::dispatch::build_op_dispatch`], which
//! pre-binds those ops ahead of any provider search.
//!
//! **Scope (mechanism only).** This proves resolution + lowering + dispatch. The
//! mock op body must lower with today's constructs (an Assert-only mock is the
//! gating shape); mock-owned mutable `state { }` (E3) and collection mutation
//! (E4) are later slices. A mock op that declares parameters is likewise outside
//! this frame (a stateful mock taking args rides E3+), so it is rejected here
//! rather than mis-lowered.

use std::collections::{HashMap, HashSet};

use ck_hir::{EffectId, FnData, FnId, FnKind, Interner, ModuleScope, OpId};
use ck_load::{LoadedFile, LoadedProject};
use ck_resolve::{ResolvedBody, lower_body, resolve_effect_mock_op_bodies};
use ck_syntax::{EffectDecl, FnDecl, SyntaxChild, SyntaxKind, SyntaxNode, TestBlock, child_nodes};
use ck_types::TypeckResults;

use super::ClosureAnalysis;
use super::CompileError;
use crate::user_fns::LoweredUserFn;

/// The lowered mock artifacts for one `test fn`: the mock operation fns to emit
/// (as ordinary codegen user fns) and the `OpId → FnId` bindings the test's
/// effect-parameter ops dispatch through.
pub(super) struct MockArtifacts<'a> {
    /// Each bundled mock op fn, lowered to Floor IR as a user fn to emit.
    pub fns: Vec<LoweredUserFn<'a>>,
    /// `OpId → mock FnId` for every op resolved to a bundled mock — the E2
    /// pre-binding [`build_op_dispatch`](crate::dispatch::build_op_dispatch)
    /// consults before the provider tree-search.
    pub bindings: HashMap<OpId, FnId>,
}

/// Resolve + lower the bundled `test { }` mocks for the effects a `test fn`
/// names as parameters. For each parameter whose type names an effect declared
/// in the closure, find the effect's mock op fns, resolve + lower each, allocate
/// a fresh [`FnId`], and bind the matching [`OpId`] to it.
///
/// # Errors
/// [`CompileError::FrontEnd`] if resolving a mock surfaces a diagnostic (the
/// front-end gate already ran, so this is defensive); [`CompileError::Codegen`]
/// if a mock op is outside this slice's frame (declares parameters).
pub(super) fn lower_test_mocks<'a>(
    inner: FnDecl<'_>,
    test_src: &str,
    loaded: &'a LoadedProject,
    analysis: &ClosureAnalysis,
    interner: &mut Interner,
) -> Result<MockArtifacts<'a>, CompileError> {
    let mut artifacts = MockArtifacts {
        fns: Vec::new(),
        bindings: HashMap::new(),
    };
    let mut seen = HashSet::new();
    for effect in param_effects(inner, test_src, analysis, interner) {
        if !seen.insert(effect) {
            continue;
        }
        if let Some((file, block)) = find_effect_mock(effect, loaded, interner) {
            lower_effect_mock(effect, file, block, analysis, interner, &mut artifacts)?;
        }
    }
    Ok(artifacts)
}

/// The effects a `test fn`'s parameters name: for each parameter, read its type
/// annotation's head identifier (out of the test's own source — the param nodes
/// index into it) and resolve it against the project effect table. A parameter
/// that is not an effect (a concrete provider, a data type) yields nothing —
/// this slice mocks only effect parameters.
fn param_effects(
    inner: FnDecl<'_>,
    test_src: &str,
    analysis: &ClosureAnalysis,
    interner: &mut Interner,
) -> Vec<EffectId> {
    let mut out = Vec::new();
    for param in inner.params() {
        let Some(ty) = param.ty() else { continue };
        let Some(name) = first_ident_text(ty.node(), test_src) else {
            continue;
        };
        let sym = interner.intern(name);
        if let Some(effect) = analysis.effects.effect(sym) {
            out.push(effect);
        }
    }
    out
}

/// Locate the [`EffectDecl`] for `effect` across the closure and return its file
/// and bundled `test { }` block, if it has one. An effect with no mock block
/// yields `None` — nothing to route.
fn find_effect_mock<'a>(
    effect: EffectId,
    loaded: &'a LoadedProject,
    interner: &mut Interner,
) -> Option<(&'a LoadedFile, TestBlock<'a>)> {
    let want = interner.effect_data(effect).name;
    for f in loaded.module_files() {
        for node in child_nodes(&f.tree) {
            let Some(decl) = EffectDecl::from_node(node) else {
                continue;
            };
            let Some(name) = decl.name() else { continue };
            if interner.intern(name.text(&f.src)) != want {
                continue;
            }
            if let Some(block) = decl.test_block() {
                return Some((f, block));
            }
        }
    }
    None
}

/// Resolve + lower one effect's mock op fns into `artifacts`: resolve every op
/// body (item scope threaded), then for each op fn pair it with its resolved
/// body, match its name to the effect's [`OpId`], lower it to Floor IR under a
/// fresh [`FnId`], and record the `OpId → FnId` binding.
fn lower_effect_mock<'a>(
    effect: EffectId,
    file: &'a LoadedFile,
    block: TestBlock<'_>,
    analysis: &ClosureAnalysis,
    interner: &mut Interner,
    artifacts: &mut MockArtifacts<'a>,
) -> Result<(), CompileError> {
    let scope = mock_scope(file, analysis, interner).ok_or_else(|| {
        CompileError::Codegen("ckc: mock effect's module has no scope".to_owned())
    })?;
    let mut diagnostics = Vec::new();
    let bodies = resolve_effect_mock_op_bodies(
        block,
        &file.src,
        scope,
        &analysis.linked.modules,
        &analysis.effects,
        interner,
        &mut diagnostics,
    );
    if !diagnostics.is_empty() {
        return Err(CompileError::FrontEnd(super::render_all(
            &diagnostics,
            "effect mock",
        )));
    }
    for (op_fn, resolved) in block.op_fns().zip(&bodies) {
        lower_mock_op(effect, file, op_fn, resolved, analysis, interner, artifacts)?;
    }
    Ok(())
}

/// Lower one mock op fn: reject a parameterised op (outside E2's frame), match
/// its name to the effect's [`OpId`], lower its body to Floor IR under a fresh
/// [`FnId`], and record the fn + its `OpId → FnId` binding.
#[allow(clippy::too_many_arguments)] // the effect + its file, the op decl + its resolved body, the closure analysis, the interner, and the accumulator — each irreducible to lowering one mock op.
fn lower_mock_op<'a>(
    effect: EffectId,
    file: &'a LoadedFile,
    op_fn: FnDecl<'_>,
    resolved: &ResolvedBody,
    analysis: &ClosureAnalysis,
    interner: &mut Interner,
    artifacts: &mut MockArtifacts<'a>,
) -> Result<(), CompileError> {
    if op_fn.params().next().is_some() {
        return Err(CompileError::Codegen(
            "ckc: a bundled mock operation with parameters is outside this slice's \
             frame (stateful mocks land in a later slice)"
                .to_owned(),
        ));
    }
    let Some(name_tok) = op_fn.name() else {
        return Ok(());
    };
    let sym = interner.intern(name_tok.text(&file.src));
    let Some(op_id) = analysis
        .effects
        .operations(effect)
        .iter()
        .copied()
        .find(|&op| interner.op_data(op).name == sym)
    else {
        return Ok(());
    };
    let Some(body_node) = op_fn.body() else {
        return Ok(());
    };
    let fn_id = interner.alloc_fn(FnData {
        name: sym,
        span: name_tok.span,
        kind: FnKind::Regular,
    });
    let hir = lower_body(body_node, resolved, &file.src, interner);
    let floor = ck_lower::lower_body(&hir, &TypeckResults::default());
    artifacts.fns.push(LoweredUserFn {
        fn_id,
        body: floor,
        params: Vec::new(),
        src: &file.src,
    });
    artifacts.bindings.insert(op_id, fn_id);
    Ok(())
}

/// The module scope for a mock effect's file, looked up the same way the test
/// discovery does (module name → linked module → scope).
fn mock_scope<'a>(
    file: &LoadedFile,
    analysis: &'a ClosureAnalysis,
    interner: &mut Interner,
) -> Option<&'a ModuleScope> {
    let module_id = file
        .module_name()
        .and_then(|m| analysis.linked.modules.module(interner.intern(m)))?;
    analysis.linked.modules.scope(module_id)
}

/// The first `Ident` token's text anywhere in `node`'s subtree (pre-order),
/// sliced from `src` — the source the node's spans index into. A type
/// annotation's head identifier is that first ident (`Beacon` in `b: Beacon`,
/// the head of `Beacon<…>`).
fn first_ident_text<'a>(node: &SyntaxNode, src: &'a str) -> Option<&'a str> {
    for child in &node.children {
        match child {
            SyntaxChild::Token(t) if t.kind == SyntaxKind::Ident => {
                return Some(&src[t.span.start.to_usize()..t.span.end.to_usize()]);
            }
            SyntaxChild::Node(n) => {
                if let Some(found) = first_ident_text(n, src) {
                    return Some(found);
                }
            }
            SyntaxChild::Token(_) => {}
        }
    }
    None
}
