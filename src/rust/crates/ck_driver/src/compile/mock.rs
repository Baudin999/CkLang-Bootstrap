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

use ck_hir::{EffectId, FnData, FnId, FnKind, Interner, LocalId, ModuleScope, OpId, Symbol};
use ck_load::{LoadedFile, LoadedProject};
use ck_lower::{ListMethods, floor_ir};
use ck_resolve::{
    ResolvedBody, lower_body, resolve_effect_mock_op_bodies, resolve_effect_mock_seed_bodies,
    resolve_effect_mock_state,
};
use ck_syntax::{EffectDecl, FnDecl, SyntaxChild, SyntaxKind, SyntaxNode, TestBlock, child_nodes};
use ck_types::{Ty, TypeckResults, lift_required_type_ref};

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
    /// Each mocked effect whose bundled mock carries an initialized `state { }`
    /// block (E3): its field initializers (lowered to Floor IR), the test-fn
    /// parameter that names it, and its mock op fns. Empty for a stateless mock
    /// (the E2 shape). The owned initializer bodies back the codegen
    /// `MockStateInput` borrows, so they live in this artifact set.
    pub states: Vec<MockStateData<'a>>,
}

/// One mocked effect's `state { }` region material (E3), owned so its lowered
/// initializer bodies outlive the codegen `TestFn` that borrows them.
pub(super) struct MockStateData<'a> {
    /// A stable per-effect key (the effect id) naming the global handle.
    pub key: u32,
    /// The `test fn` parameter [`LocalId`] naming this effect.
    pub param_local: LocalId,
    /// The state fields' lowered initializers, in `state { }` declaration order.
    pub fields: Vec<MockFieldData<'a>>,
    /// The mock op-fn ids whose bodies read *or mutate* this effect's state
    /// fields (E3 read / E4 mutate).
    pub op_fns: Vec<FnId>,
    /// The mock `seed fn` ids (E4): setup helpers run once at test entry before
    /// the test body. Emitted like op fns and sharing their state-field access.
    pub seed_fns: Vec<FnId>,
}

/// One state field's lowered initializer (E3): its name, its value expression as
/// its own Floor IR body, the source text its spans index into, and — for a
/// `List<T>` field — the lifted element type (E4), so an empty `[]` still has a
/// known element stride/repr for `.append` and read-back.
pub(super) struct MockFieldData<'a> {
    pub name: Symbol,
    pub init: floor_ir::Body,
    pub src: &'a str,
    pub elem: Option<Ty>,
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
        states: Vec::new(),
    };
    let mut seen = HashSet::new();
    for (effect, param_local) in param_effects(inner, test_src, analysis, interner) {
        if !seen.insert(effect) {
            continue;
        }
        if let Some((file, block)) = find_effect_mock(effect, loaded, interner) {
            lower_effect_mock(
                effect,
                param_local,
                file,
                block,
                analysis,
                interner,
                &mut artifacts,
            )?;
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
) -> Vec<(EffectId, LocalId)> {
    let mut out = Vec::new();
    // The test body's resolver binds parameters first, in order, so parameter
    // `i` is `LocalId(i)` — the local the test body's `s.field` reference
    // resolves to (E3).
    for (i, param) in inner.params().enumerate() {
        let Some(ty) = param.ty() else { continue };
        let Some(name) = first_ident_text(ty.node(), test_src) else {
            continue;
        };
        let sym = interner.intern(name);
        if let Some(effect) = analysis.effects.effect(sym) {
            let local = LocalId(u32::try_from(i).unwrap_or(u32::MAX));
            out.push((effect, local));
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
#[allow(clippy::too_many_arguments)] // the effect + the param local naming it, its file + mock block, the closure analysis, the interner, and the accumulator — each irreducible to lowering one effect's mock.
fn lower_effect_mock<'a>(
    effect: EffectId,
    param_local: LocalId,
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
    // E4: the interned `.append` / `.clear` method names, so F1 classifies the
    // method-call sugar in every mock op / seed body into a `ListMutate`.
    let list_methods = ListMethods {
        append: Some(interner.intern("append")),
        clear: Some(interner.intern("clear")),
    };
    let mut op_fns = Vec::new();
    for (op_fn, resolved) in block.op_fns().zip(&bodies) {
        if let Some(fn_id) = lower_mock_op(
            effect,
            file,
            op_fn,
            resolved,
            (analysis, interner),
            list_methods,
            artifacts,
        )? {
            op_fns.push(fn_id);
        }
    }
    // E4: resolve + lower the mock's `seed fn`s (setup helpers run at test
    // entry, before the body). Lowered like op fns but with no `OpId` binding —
    // the test never calls a seed by name.
    let seed_fns = lower_mock_seeds(
        file,
        block,
        scope,
        analysis,
        interner,
        list_methods,
        artifacts,
    )?;
    // E3/E4: build the mock's state region material — its lowered field
    // initializers plus the param + op fns + seed fns that read/mutate them.
    let fields = lower_mock_state(file, block, scope, analysis, interner)?;
    if !fields.is_empty() {
        artifacts.states.push(MockStateData {
            key: effect.0,
            param_local,
            fields,
            op_fns,
            seed_fns,
        });
    }
    Ok(())
}

/// Resolve + lower one effect mock's `seed fn` bodies (E4) to codegen user fns,
/// returning their fresh [`FnId`]s in source order. Each seed is a no-arg,
/// `Unit`-returning setup helper; a parameterised seed is outside this frame
/// (rejected, like a parameterised op). Resolution stays in `ck_resolve`
/// ([`resolve_effect_mock_seed_bodies`]); lowering (with the E4 method-call
/// classification) is the driver's.
fn lower_mock_seeds<'a>(
    file: &'a LoadedFile,
    block: TestBlock<'_>,
    scope: &ModuleScope,
    analysis: &ClosureAnalysis,
    interner: &mut Interner,
    list_methods: ListMethods,
    artifacts: &mut MockArtifacts<'a>,
) -> Result<Vec<FnId>, CompileError> {
    let mut diagnostics = Vec::new();
    let bodies = resolve_effect_mock_seed_bodies(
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
            "effect mock seed",
        )));
    }
    let mut seed_fns = Vec::new();
    for (seed, resolved) in block.seed_fns().zip(&bodies) {
        let Some(inner) = seed.inner_fn() else {
            continue;
        };
        if let Some(fn_id) =
            lower_mock_helper(file, inner, resolved, list_methods, interner, artifacts)?
        {
            seed_fns.push(fn_id);
        }
    }
    Ok(seed_fns)
}

/// Lower one no-arg mock helper fn (a `seed fn`, E4) to a codegen user fn under a
/// fresh [`FnId`]: reject a parameterised helper (outside this frame), lower its
/// body with the E4 method-call classification, and push it onto `artifacts`.
/// Returns the fresh id, or `None` for a malformed (bodiless) helper.
fn lower_mock_helper<'a>(
    file: &'a LoadedFile,
    inner: FnDecl<'_>,
    resolved: &ResolvedBody,
    list_methods: ListMethods,
    interner: &mut Interner,
    artifacts: &mut MockArtifacts<'a>,
) -> Result<Option<FnId>, CompileError> {
    if inner.params().next().is_some() {
        return Err(CompileError::Codegen(
            "ckc: a bundled mock `seed fn` with parameters is outside this slice's frame"
                .to_owned(),
        ));
    }
    let (Some(name_tok), Some(body_node)) = (inner.name(), inner.body()) else {
        return Ok(None);
    };
    let sym = interner.intern(name_tok.text(&file.src));
    let fn_id = interner.alloc_fn(FnData {
        name: sym,
        span: name_tok.span,
        kind: FnKind::Regular,
    });
    let hir = lower_body(body_node, resolved, &file.src, interner);
    let floor = ck_lower::lower_body_with(&hir, &TypeckResults::default(), list_methods);
    artifacts.fns.push(LoweredUserFn {
        fn_id,
        body: floor,
        params: Vec::new(),
        src: &file.src,
    });
    Ok(Some(fn_id))
}

/// Resolve + lower one effect mock's `state { }` field initializers to owned
/// Floor IR bodies (E3), in declaration order. Empty for a mock with no `state`
/// block. Resolution stays in `ck_resolve` ([`resolve_effect_mock_state`]);
/// lowering is the driver's, exactly as [`lower_mock_op`] lowers an op body.
fn lower_mock_state<'a>(
    file: &'a LoadedFile,
    block: TestBlock<'_>,
    scope: &ModuleScope,
    analysis: &ClosureAnalysis,
    interner: &mut Interner,
) -> Result<Vec<MockFieldData<'a>>, CompileError> {
    let mut diagnostics = Vec::new();
    let bodies = resolve_effect_mock_state(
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
            "effect mock state",
        )));
    }
    let Some(state) = block.state_block() else {
        return Ok(Vec::new());
    };
    let mut fields = Vec::new();
    let with_value: Vec<_> = state.fields().filter(|f| f.value().is_some()).collect();
    for (field, resolved) in with_value.iter().zip(&bodies) {
        let (Some(name_tok), Some(value)) = (field.name(), field.value()) else {
            continue;
        };
        let name = interner.intern(name_tok.text(&file.src));
        // E4: lift the declared element type off a `List<T>` annotation so an
        // empty `[]` initializer still fixes the element stride/repr. A non-list
        // field (`count: Int`) has no `<…>` arg, so this is `None`.
        let elem = list_elem_ty(*field, &file.src, scope, interner);
        let hir = lower_body(value, resolved, &file.src, interner);
        let floor = ck_lower::lower_body(&hir, &TypeckResults::default());
        fields.push(MockFieldData {
            name,
            init: floor,
            src: &file.src,
            elem,
        });
    }
    Ok(fields)
}

/// Lift the element type of a `List<T>` state field off its annotation (E4): the
/// first type argument of the field's declared type (`Int` in `List<Int>`). A
/// field with no `<…>` argument (a scalar `count: Int`) yields `None`. Resolution
/// stays manifest — the type is read straight from the syntax
/// ([`lift_required_type_ref`]).
fn list_elem_ty(
    field: ck_syntax::StateField<'_>,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
) -> Option<Ty> {
    // The element type is the first `TypeExpr` inside the field type's
    // `GenericArgs` child (`Int` in `List<Int>`). A field with no `<…>` (a
    // scalar `count: Int`) has no such child, so this yields `None`.
    let field_ty = field.ty()?;
    let elem_ref = child_nodes(field_ty.node())
        .find(|n| n.kind == SyntaxKind::GenericArgs)
        .into_iter()
        .flat_map(child_nodes)
        .find_map(ck_syntax::TypeRef::from_node)?;
    Some(lift_required_type_ref(elem_ref, src, scope, interner, &[]))
}

/// Lower one mock op fn: reject a parameterised op (outside E2's frame), match
/// its name to the effect's [`OpId`], lower its body to Floor IR (with the E4
/// method-call classification) under a fresh [`FnId`], and record the fn + its
/// `OpId → FnId` binding.
#[allow(clippy::too_many_arguments)] // the effect + its file, the op decl + its resolved body, the (analysis, interner) pair, the E4 method names, and the accumulator — each irreducible to lowering one mock op.
fn lower_mock_op<'a>(
    effect: EffectId,
    file: &'a LoadedFile,
    op_fn: FnDecl<'_>,
    resolved: &ResolvedBody,
    ctx: (&ClosureAnalysis, &mut Interner),
    list_methods: ListMethods,
    artifacts: &mut MockArtifacts<'a>,
) -> Result<Option<FnId>, CompileError> {
    let (analysis, interner) = ctx;
    if op_fn.params().next().is_some() {
        return Err(CompileError::Codegen(
            "ckc: a bundled mock operation with parameters is outside this slice's \
             frame (stateful mocks land in a later slice)"
                .to_owned(),
        ));
    }
    let Some(name_tok) = op_fn.name() else {
        return Ok(None);
    };
    let sym = interner.intern(name_tok.text(&file.src));
    let Some(op_id) = analysis
        .effects
        .operations(effect)
        .iter()
        .copied()
        .find(|&op| interner.op_data(op).name == sym)
    else {
        return Ok(None);
    };
    let Some(body_node) = op_fn.body() else {
        return Ok(None);
    };
    let fn_id = interner.alloc_fn(FnData {
        name: sym,
        span: name_tok.span,
        kind: FnKind::Regular,
    });
    let hir = lower_body(body_node, resolved, &file.src, interner);
    let floor = ck_lower::lower_body_with(&hir, &TypeckResults::default(), list_methods);
    artifacts.fns.push(LoweredUserFn {
        fn_id,
        body: floor,
        params: Vec::new(),
        src: &file.src,
    });
    artifacts.bindings.insert(op_id, fn_id);
    Ok(Some(fn_id))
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
