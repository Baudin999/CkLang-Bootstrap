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
//! **Scope.** E2 proved resolution + lowering + dispatch; E3/E4 added the mock's
//! `state { }` region (allocate / read / mutate) and `seed fn` execution; **E5**
//! lifts a mock op's **parameters** — `fn info(msg: String)` threads the effect
//! call's argument into `msg` (lowered like an S1 user fn, its parameters bound
//! above the test-block items' locals) — plus the record-element read-back the
//! greeter's `List<LogLine>` mock needs (the driver computes each `List<T>`
//! field's element layout, E5). A `seed fn` still takes no parameters (rejected).
//!
//! **The remaining untyped sliver (LC1), narrowed.** A mock **op** body is
//! typed since the operators-B2 finishing pass (`lower_mock_op` runs the
//! seeded `slot_body_types` check, seeded with the outer-frame `state { }`
//! binders plus the op's own parameters, so a `==` / `+` — now a
//! `MethodCall` — resolves to its coherence-settled impl method). A mock
//! **`seed fn`** body and a **`state { }` initializer** body are still
//! lowered with `TypeckResults::default()` (`lower_mock_helper` /
//! `lower_mock_state`): the A1 typecheck pass does not check them (neither is
//! a top-level `fn` — no lifted signature, and each body resolves with the
//! test-block items bound as an outer frame, a shape `check_fn_body` has no
//! entry for). Per the honesty rule they are threaded with what exists —
//! nothing — so a seed/state-initializer allocation still reports
//! `arena_size::UntypedAllocation`, never a guess. Checking those two bodies
//! is a `ck_types` follow-up slice, not LC1.

use std::collections::HashMap;

use ck_codegen::{ElemField, ElemLayout};
use ck_hir::{
    EffectId, FnData, FnId, FnKind, Interner, LocalId, ModuleScope, OpId, Symbol, TypeId,
};
use ck_load::{LoadedFile, LoadedProject};
use ck_lower::{ListMethods, floor_ir, layout::ValueRepr};
use ck_resolve::{
    ResolvedBody, lower_body, resolve_effect_mock_op_bodies, resolve_effect_mock_seed_bodies,
    resolve_effect_mock_state,
};
use ck_span::Span;
use ck_syntax::{
    DeclHead, EffectDecl, FnDecl, StateField, SyntaxChild, SyntaxKind, SyntaxNode, TestBlock,
    child_nodes,
};
use ck_types::{Ty, TypeckResults, lift_required_type_ref};

use super::ClosureAnalysis;
use super::CompileError;
use super::Tables;
use crate::user_fns::LoweredUserFn;

/// One mocked effect's lowered mock, resolved **once per effect** and shared by
/// every `test fn` that names it (P2.6 dedup): the mock operation + `seed fn`s to
/// emit (as ordinary codegen user fns, each with a stable [`FnId`]), the
/// `OpId → FnId` bindings the effect's ops dispatch through, and — for a stateful
/// mock — its `state { }` region material. A mock is a property of the *effect*,
/// identical for every test, so lowering it once (a) gives shared fn code emitted
/// a single time in the one test object (no duplicate `ck_user_fn_<id>` /
/// `ck_mock_state_<id>` symbol when two tests share an effect) and (b) keeps the
/// op→fn dispatch binding consistent across those tests.
pub(super) struct SharedMock<'a> {
    /// Each bundled mock op / `seed fn`, lowered to Floor IR as a user fn to emit
    /// once. Stable [`FnId`]s (allocated here), so the deduped emission and the
    /// dispatch bindings agree across every test that mocks this effect.
    pub fns: Vec<LoweredUserFn<'a>>,
    /// `OpId → mock FnId` for every op resolved to this bundled mock — the E2
    /// pre-binding [`build_op_dispatch`](crate::dispatch::build_op_dispatch)
    /// consults before the provider tree-search.
    pub bindings: HashMap<OpId, FnId>,
    /// The mock's initialized `state { }` region material (E3), or `None` for a
    /// stateless mock (the E2 shape). The owned initializer bodies back the codegen
    /// `MockStateInput` borrows, so they live in this shared mock.
    pub state: Option<SharedMockState<'a>>,
}

/// One mocked effect's `state { }` region material (E3), owned so its lowered
/// initializer bodies outlive the codegen `MockStateInput` that borrows them. The
/// region is **per effect** (its layout + global handle are identical for every
/// test) — a `test fn` supplies only its own parameter [`LocalId`] at emit time,
/// so each test re-inits the shared region from these initializers at its own
/// (sequential) entry: fresh state per test invocation, one shared symbol.
pub(super) struct SharedMockState<'a> {
    /// A stable per-effect key (the effect id) naming the global handle.
    pub key: u32,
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
/// `List<T>` field — the driver-computed element layout (E4 scalar / E5 record),
/// so an empty `[]` still has a known element stride/read-shape for `.append`
/// and read-back.
pub(super) struct MockFieldData<'a> {
    pub name: Symbol,
    pub init: floor_ir::Body,
    pub src: &'a str,
    pub elem: Option<ElemLayout>,
}

/// Resolve + lower one effect's bundled `test { }` mock **once**, shared by every
/// `test fn` that names it (P2.6 dedup). Finds the effect's mock op fns, lowers
/// each under a fresh stable [`FnId`], binds the matching [`OpId`], and builds the
/// state region material — with no `test fn` parameter baked in, so the result is
/// reusable across tests. Returns `None` for an effect with no bundled mock
/// (nothing to route).
///
/// # Errors
/// [`CompileError::FrontEnd`] if resolving a mock surfaces a diagnostic (the
/// front-end gate already ran, so this is defensive); [`CompileError::Codegen`]
/// if a mock `seed fn` is outside this slice's frame (declares parameters).
pub(super) fn lower_effect_mock_shared<'a>(
    effect: EffectId,
    loaded: &'a LoadedProject,
    analysis: &ClosureAnalysis,
    interner: &mut Interner,
    tables: &Tables,
) -> Result<Option<SharedMock<'a>>, CompileError> {
    let Some((file, block)) = find_effect_mock(effect, loaded, interner) else {
        return Ok(None);
    };
    let mut mock = SharedMock {
        fns: Vec::new(),
        bindings: HashMap::new(),
        state: None,
    };
    lower_effect_mock(
        effect,
        (file, block),
        (loaded, analysis),
        interner,
        &mut mock,
        tables,
    )?;
    Ok(Some(mock))
}

/// The effects a `test fn`'s parameters name: for each parameter, read its type
/// annotation's head identifier (out of the test's own source — the param nodes
/// index into it) and resolve it against the project effect table. A parameter
/// that is not an effect (a concrete provider, a data type) yields nothing —
/// this slice mocks only effect parameters.
pub(super) fn param_effects(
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

/// Resolve + lower one effect's mock op fns into `mock`: resolve every op
/// body (item scope threaded), then for each op fn pair it with its resolved
/// body, match its name to the effect's [`OpId`], lower it to Floor IR under a
/// fresh [`FnId`], and record the `OpId → FnId` binding.
fn lower_effect_mock<'a>(
    effect: EffectId,
    mock_block: (&'a LoadedFile, TestBlock<'_>),
    closure: (&'a LoadedProject, &ClosureAnalysis),
    interner: &mut Interner,
    mock: &mut SharedMock<'a>,
    tables: &Tables,
) -> Result<(), CompileError> {
    let (file, block) = mock_block;
    let (loaded, analysis) = closure;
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
            &crate::load::display_path(&file.path),
            &file.src,
        )));
    }
    // E4: the interned `.append` / `.clear` method names, so F1 classifies the
    // method-call sugar in every mock op / seed body into a `ListMutate`.
    let list_methods = ListMethods {
        append: Some(interner.intern("append")),
        clear: Some(interner.intern("clear")),
    };
    // E5: a parameterised mock op fn (`fn info(msg: String)`) is resolved with the
    // test-block items bound as an outer frame first, so its own parameters start
    // at `LocalId(item_count)`. Pass that base so codegen binds `msg` to the local
    // its body references, above the state fields' locals.
    let param_base = test_block_item_count(block);
    // Operators B2 / debt #35: the outer-frame state seeds so a type-checked op
    // body resolves a bare `count`'s type (see `lower_mock_op`).
    let state_seeds = mock_state_seeds(block, &file.src, scope, interner);
    let mut op_fns = Vec::new();
    for (op_fn, resolved) in block.op_fns().zip(&bodies) {
        if let Some(fn_id) = lower_mock_op(
            effect,
            file,
            (op_fn, resolved),
            (analysis, interner),
            (list_methods, param_base),
            mock,
            (scope, tables, &state_seeds),
        )? {
            op_fns.push(fn_id);
        }
    }
    // E4: resolve + lower the mock's `seed fn`s (setup helpers run at test
    // entry, before the body). Lowered like op fns but with no `OpId` binding —
    // the test never calls a seed by name.
    let seed_fns = lower_mock_seeds(file, block, scope, analysis, interner, list_methods, mock)?;
    // E3/E4/E5: build the mock's state region material — its lowered field
    // initializers plus the op fns + seed fns that read/mutate them. Shared per
    // effect (no `test fn` param baked in); each test supplies its own param
    // local at emit time and re-inits from these initializers.
    let fields = lower_mock_state(file, block, scope, (loaded, analysis), interner)?;
    if !fields.is_empty() {
        mock.state = Some(SharedMockState {
            key: effect.0,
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
    mock: &mut SharedMock<'a>,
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
            &crate::load::display_path(&file.path),
            &file.src,
        )));
    }
    let mut seed_fns = Vec::new();
    for (seed, resolved) in block.seed_fns().zip(&bodies) {
        let Some(inner) = seed.inner_fn() else {
            continue;
        };
        if let Some(fn_id) = lower_mock_helper(file, inner, resolved, list_methods, interner, mock)?
        {
            seed_fns.push(fn_id);
        }
    }
    Ok(seed_fns)
}

/// Lower one no-arg mock helper fn (a `seed fn`, E4) to a codegen user fn under a
/// fresh [`FnId`]: reject a parameterised helper (outside this frame), lower its
/// body with the E4 method-call classification, and push it onto `mock`.
/// Returns the fresh id, or `None` for a malformed (bodiless) helper.
fn lower_mock_helper<'a>(
    file: &'a LoadedFile,
    inner: FnDecl<'_>,
    resolved: &ResolvedBody,
    list_methods: ListMethods,
    interner: &mut Interner,
    mock: &mut SharedMock<'a>,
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
    let local_names = super::local_binder_names(resolved);
    // LC1 sliver: a mock body is unchecked by the A1 pass (module docs), so it
    // honestly lowers untyped — never a guessed side-table. It threads no
    // match-arm tags either (a bare-variant `match` in a mock body fails
    // honestly, as before LC2).
    let floor = ck_lower::lower_body_with(
        &hir,
        &TypeckResults::default(),
        &file.src,
        list_methods,
        &local_names,
        &ck_lower::VariantFacts::default(),
        (interner.string_id(), interner.empty_string_id()),
        &ck_lower::GenericStamps::default(),
    )
    .map_err(|e| super::lowering_failed(&e))?;
    mock.fns.push(LoweredUserFn {
        fn_id,
        body: floor,
        params: Vec::new(),
        ret: Ty::Unit,
        src: &file.src,
        param_base: 0,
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
    closure: (&LoadedProject, &ClosureAnalysis),
    interner: &mut Interner,
) -> Result<Vec<MockFieldData<'a>>, CompileError> {
    let (loaded, analysis) = closure;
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
            &crate::load::display_path(&file.path),
            &file.src,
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
        // E4/E5: compute the declared element layout off a `List<T>` annotation so
        // an empty `[]` initializer still fixes the element stride + read shape. A
        // non-list field (`count: Int`) has no `<…>` arg, so this is `None`.
        let elem = list_elem_layout(*field, &file.src, scope, (loaded, analysis), interner);
        let hir = lower_body(value, resolved, &file.src, interner);
        // LC1 sliver: a mock state initializer is unchecked by the A1 pass
        // (module docs), so it honestly lowers untyped.
        let floor = ck_lower::lower_body(&hir, &TypeckResults::default(), &file.src)
            .map_err(|e| super::lowering_failed(&e))?;
        fields.push(MockFieldData {
            name,
            init: floor,
            src: &file.src,
            elem,
        });
    }
    Ok(fields)
}

/// Compute the element layout of a `List<T>` state field off its annotation (E4
/// scalar / E5 record): lift the first type argument (`LogLine` in
/// `List<LogLine>`, `Int` in `List<Int>`) and map it to an [`ElemLayout`]. A
/// field with no `<…>` argument (a scalar `count: Int`) yields `None`. Resolution
/// stays manifest — the element type is read straight from the syntax.
fn list_elem_layout(
    field: ck_syntax::StateField<'_>,
    src: &str,
    scope: &ModuleScope,
    closure: (&LoadedProject, &ClosureAnalysis),
    interner: &mut Interner,
) -> Option<ElemLayout> {
    // The element type is the first `TypeExpr` inside the field type's
    // `GenericArgs` child (`LogLine` in `List<LogLine>`). A field with no `<…>`
    // (a scalar `count: Int`) has no such child, so this yields `None`.
    let field_ty = field.ty()?;
    let elem_ref = child_nodes(field_ty.node())
        .find(|n| n.kind == SyntaxKind::GenericArgs)
        .into_iter()
        .flat_map(child_nodes)
        .find_map(ck_syntax::TypeRef::from_node)?;
    let ty = lift_required_type_ref(elem_ref, src, scope, interner, &[]);
    ty_elem_layout(&ty, closure, interner)
}

/// Map a lifted element [`Ty`] to its codegen [`ElemLayout`]: a scalar / `String`
/// / bare-variant type is one value shape ([`scalar_kind`]); a **record** type
/// (`LogLine`) expands to its fields in declaration order ([`record_elem_fields`],
/// E5). Any other shape (a nested collection, a payload-carrying variant) is
/// outside the mock element frame — `None`.
fn ty_elem_layout(
    ty: &Ty,
    closure: (&LoadedProject, &ClosureAnalysis),
    interner: &mut Interner,
) -> Option<ElemLayout> {
    if let Some(kind) = scalar_kind(ty, interner) {
        return Some(ElemLayout::Scalar(kind));
    }
    let Ty::Nominal { id, .. } = ty else {
        return None;
    };
    record_elem_fields(*id, closure, interner).map(ElemLayout::Record)
}

/// The scalar shape of a value type as its general [`ValueRepr`], or `None` for a
/// non-scalar (a record, a nested collection): a scalar leaf is
/// [`ValueRepr::Scalar`] at its genuine width (the ONE generic sub-word law), a
/// `String` the [`ValueRepr::Str`] `(ptr, len)` pair, and a **bare `data` type**
/// (`LogLevel`) its one-`i64` discriminant tag ([`ValueRepr::Variant`], P2.3).
fn scalar_kind(ty: &Ty, interner: &Interner) -> Option<ValueRepr> {
    if let Some(repr) = ck_types::leaf_repr_of(ty, interner) {
        return Some(ValueRepr::Scalar(repr));
    }
    match ty {
        // `String`/`EmptyString` by the well-known id (owned debt #3), never a
        // name — before the bare-variant test (they are nominals now).
        Ty::Nominal { id, .. } if interner.is_string_or_empty(*id) => Some(ValueRepr::Str),
        _ if is_bare_variant_type(ty, interner) => Some(ValueRepr::Variant),
        _ => None,
    }
}

/// Whether `ty` is a **bare `data` type** — one whose value is stored as a single
/// `i64` discriminant tag (P2.3). `data` is or-union sugar, so a field typed
/// `level: LogLevel` lifts to a [`Ty::Union`] of the variants' own [`TypeId`]s
/// (not the parent [`Nominal`](Ty::Nominal)); this recognizes both that union and
/// a direct parent/variant nominal, requiring every variant to be payload-free.
fn is_bare_variant_type(ty: &Ty, interner: &Interner) -> bool {
    match ty {
        Ty::Nominal { id, .. } => is_bare_data(*id, interner) || is_bare_variant(*id, interner),
        Ty::Union(members) => {
            !members.is_empty()
                && members.iter().all(|m| match m {
                    Ty::Nominal { id, .. } => is_bare_variant(*id, interner),
                    _ => false,
                })
        }
        _ => false,
    }
}

/// Whether `id` names a **bare** `data` type directly (its parent id) — every
/// variant payload-free.
fn is_bare_data(id: TypeId, interner: &Interner) -> bool {
    interner
        .data_info(id)
        .is_some_and(|info| info.variants.iter().all(|v| v.payload_arity == 0))
}

/// Whether `id` is one **variant** of a bare `data` type (`LogLevel::Info`) — its
/// parent is a bare `data` type ([`is_bare_data`]).
fn is_bare_variant(id: TypeId, interner: &Interner) -> bool {
    interner
        .variant_parent(id)
        .is_some_and(|parent| is_bare_data(parent, interner))
}

/// The record-element field layout for a `List<Record>` state field (E5): find
/// the record decl named by `id` across the closure and lift each field's type to
/// its scalar shape, in declaration order (`level: LogLevel` → variant,
/// `message: String` → str). Returns `None` if the record is not found or a field
/// is non-scalar (a nested record / collection — outside this slice's frame).
fn record_elem_fields(
    id: TypeId,
    closure: (&LoadedProject, &ClosureAnalysis),
    interner: &mut Interner,
) -> Option<Vec<ElemField>> {
    let (loaded, analysis) = closure;
    let want = interner.type_data(id).name;
    for f in loaded.module_files() {
        let Some(scope) = f
            .module_name()
            .and_then(|m| analysis.linked.modules.module(interner.intern(m)))
            .and_then(|mid| analysis.linked.modules.scope(mid))
        else {
            continue;
        };
        for node in child_nodes(&f.tree) {
            let Some(DeclHead::Record(rd)) = DeclHead::from_node(node) else {
                continue;
            };
            let Some(name) = rd.name() else { continue };
            if interner.intern(name.text(&f.src)) != want {
                continue;
            }
            return record_fields_layout(rd, &f.src, scope, interner);
        }
    }
    None
}

/// Lift each field of a record decl to an [`ElemField`] (name + scalar shape), in
/// declaration order. `None` if any field is malformed or non-scalar.
fn record_fields_layout(
    rd: ck_syntax::RecordDecl<'_>,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
) -> Option<Vec<ElemField>> {
    let mut out = Vec::new();
    for rf in rd.fields() {
        let (Some(name_tok), Some(tr)) = (rf.name(), rf.ty()) else {
            return None;
        };
        let name = interner.intern(name_tok.text(src));
        let fty = lift_required_type_ref(tr, src, scope, interner, &[]);
        let kind = scalar_kind(&fty, interner)?;
        out.push(ElemField { name, kind });
    }
    Some(out)
}

/// Lower one mock op fn: match its name to the effect's [`OpId`], lift its
/// manifest parameter types (E5 — `fn info(msg: String)` threads the effect
/// call's argument into `msg`), lower its body to Floor IR (with the E4
/// method-call classification) under a fresh [`FnId`], and record the fn + its
/// `OpId → FnId` binding. `param_base` is the [`LocalId`] the op's first
/// parameter binds to (above the test-block items' locals).
#[allow(clippy::too_many_arguments)] // the effect + its file, the op decl + its resolved body, the (analysis, interner) pair, the (E4 method names, E5 param base) pair, the accumulator, and the (scope, project tables, outer-frame seeds) type-check context — each irreducible to lowering one mock op.
fn lower_mock_op<'a>(
    effect: EffectId,
    file: &'a LoadedFile,
    op: (FnDecl<'_>, &ResolvedBody),
    ctx: (&ClosureAnalysis, &mut Interner),
    lowering: (ListMethods, u32),
    mock: &mut SharedMock<'a>,
    typeck: (&ModuleScope, &Tables, &[(Span, Ty)]),
) -> Result<Option<FnId>, CompileError> {
    let (op_fn, resolved) = op;
    let (analysis, interner) = ctx;
    let (list_methods, param_base) = lowering;
    let (scope, tables, state_seeds) = typeck;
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
    let params = lift_fn_params(op_fn, file, analysis, interner);
    let fn_id = interner.alloc_fn(FnData {
        name: sym,
        span: name_tok.span,
        kind: FnKind::Regular,
    });
    let hir = lower_body(body_node, resolved, &file.src, interner);
    let local_names = super::local_binder_names(resolved);
    // Operators B2 / debt #35: type-check the mock op body against the
    // project-global tables, seeded with the outer-frame binders (state fields)
    // plus this op's own parameters, so a `==` / `+` — now a `MethodCall` —
    // resolves to its coherence-settled impl method (diagnostics discarded).
    let seeds = op_body_seeds(op_fn, &file.src, scope, state_seeds, interner);
    let types = super::typecheck::slot_body_types(
        &hir, body_node, resolved, &seeds, tables, &file.src, scope, interner,
    );
    let mut method_impls = super::mono::method_impls_for_body(&hir, &types, interner, tables);
    // Transitional E3 mock op body: a `state { }` read is an outer-frame `Ref(Local)`
    // only the call-arg path materializes, not the inline leaf's operand emit (no hot loop).
    method_impls.clear_inline();
    let floor = ck_lower::lower_body_full(
        &hir,
        &types,
        &file.src,
        list_methods,
        &local_names,
        &ck_lower::VariantFacts::default(),
        &ck_lower::layout::RecordLayouts::default(),
        (interner.string_id(), interner.empty_string_id()),
        &ck_lower::GenericStamps::default(),
        &method_impls,
        &ck_lower::RaiseFacts::default(),
        ck_lower::ArenaFacts::default(),
        ck_lower::SupervisorFacts::default(),
        ck_lower::TestFacts::default(),
        ck_lower::LoopFacts::default(),
        &ck_lower::StateFacts::default(),
        ck_lower::SchedulerFacts::default(),
    )
    .map_err(|e| super::lowering_failed(&e))?;
    mock.fns.push(LoweredUserFn {
        fn_id,
        body: floor,
        params,
        ret: Ty::Unit,
        src: &file.src,
        param_base,
    });
    mock.bindings.insert(op_id, fn_id);
    Ok(Some(fn_id))
}

/// The outer-frame type seeds for a mock member body's type-check: each
/// `state { }` field's declared type keyed by its name-token span (the span the
/// resolver binds the field's outer-frame local at — the same
/// [`ck_types::actor_state_seeds`] discipline the actor path uses). A bare
/// sibling reference (`count`) then synthesizes its declared type instead of the
/// fail-soft `Unknown`. Empty for a mock with no `state { }` block.
fn mock_state_seeds(
    block: TestBlock<'_>,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
) -> Vec<(Span, Ty)> {
    let Some(state) = block.state_block() else {
        return Vec::new();
    };
    let mut seeds = Vec::new();
    for field in state.fields() {
        let (Some(name_tok), Some(tr)) = (StateField::name(&field), field.ty()) else {
            continue;
        };
        let ty = lift_required_type_ref(tr, src, scope, interner, &[]);
        seeds.push((name_tok.span, ty));
    }
    seeds
}

/// The full seed set for one op body's type-check: the shared outer-frame state
/// seeds plus this op's own parameters (E5 — `fn info(msg: String)` seeds `msg`
/// at `String`), each keyed by its name-token span. The two never collide (a
/// param cannot re-use a sibling state field's name — E0305).
fn op_body_seeds(
    op_fn: FnDecl<'_>,
    src: &str,
    scope: &ModuleScope,
    state_seeds: &[(Span, Ty)],
    interner: &mut Interner,
) -> Vec<(Span, Ty)> {
    let mut seeds = state_seeds.to_vec();
    for param in op_fn.params() {
        let (Some(name_tok), Some(tr)) = (param.name(), param.ty()) else {
            continue;
        };
        let ty = lift_required_type_ref(tr, src, scope, interner, &[]);
        seeds.push((name_tok.span, ty));
    }
    seeds
}

/// Lift a mock op fn's parameter types off its signature (E5, manifest typing) —
/// the `String` nominal for `fn info(msg: String)`. Each annotation lifts against the
/// effect module's scope; codegen turns each into its ABI value list (a `String`
/// is the `(ptr, len)` pair, an `Int` one `i64`). A parameter with an
/// unresolvable scope or annotation lifts to [`Ty::Unknown`], which codegen
/// rejects at emit — so a genuinely out-of-frame mock op still fails loudly.
fn lift_fn_params(
    op_fn: FnDecl<'_>,
    file: &LoadedFile,
    analysis: &ClosureAnalysis,
    interner: &mut Interner,
) -> Vec<Ty> {
    let Some(scope) = mock_scope(file, analysis, interner) else {
        return op_fn.params().map(|_| Ty::Unknown).collect();
    };
    op_fn
        .params()
        .map(|p| match p.ty() {
            Some(tr) => lift_required_type_ref(tr, &file.src, scope, interner, &[]),
            None => Ty::Unknown,
        })
        .collect()
}

/// The number of members a `test { }` mock block declares (state fields + `seed
/// fn`s + op fns): the count of outer-frame locals the resolver binds above each
/// op / seed body, so a mock op's own parameters start at `LocalId(count)` (E5).
fn test_block_item_count(block: TestBlock<'_>) -> u32 {
    let states = block.state_block().map_or(0, |s| s.fields().count());
    let seeds = block.seed_fns().count();
    let ops = block.op_fns().count();
    u32::try_from(states + seeds + ops).unwrap_or(u32::MAX)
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
