//! User-defined function application — the S1 slice's codegen half.
//!
//! Today a call collapses to an *intrinsic* leaf (a floor symbol). This module
//! adds the missing case: an actor's `spawn` body (or a `fn main`) may call a
//! user-defined `fn` that takes parameters and uses them. Each transitively
//! reachable user callee the driver discovered is emitted into the *same*
//! Cranelift module as its own `Linkage::Local` function ([`emit_user_fns`]),
//! its parameters bound to the entry block's Cranelift block params
//! ([`emit_user_fn_body`]); a call site then folds through the resulting
//! `FnId → FuncId` map to an ordinary `fb.ins().call(...)` ([`emit_user_call`]).
//!
//! **One uniform ABI for n≥0 parameters and the return** (the project owner's
//! hard constraint), selected on the value's shape/width from the settled
//! snapshots — never a type name ([`abi_types`]): a `String` is its
//! `(position, len)` pair, a scalar its genuine machine width, a floor handle
//! one word. `Unit` is void; a 0-parameter fn is the `n = 0` case.
//!
//! **Records** (FC-a, revised by the region law — `plan_actor_state.md` §0/§8
//! step 5): a record **parameter** crosses **by reference** — ONE pointer word,
//! the record's base — so the callee's local IS the caller's record and an
//! in-place `with mut` through a receiver writes the memory the caller passed
//! (the actor region law: `ActorSpawn::spawn(c)` hands the region base, and a
//! binding mutated in one dispatch is observed by the next). A record
//! **return** still crosses by value as its flattened word sequence (a callee
//! frame dies at return — returning its base would dangle). Selection stays on
//! the shape (`RecordLayouts` row), never a name; tuples and mixed unions keep
//! their by-value flatten (sealed values, no receiver law).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use cranelift_codegen::ir::{AbiParam, InstBuilder, MemFlagsData, Signature, Type, Value};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
use cranelift_module::{FuncId, Linkage, Module};
use cranelift_object::ObjectModule;

use ck_hir::{FnId, LocalId};
use ck_types::Ty;

use ck_lower::floor_ir::{self, ExprId};
use ck_lower::layout::{ClifRepr, RecordLayouts, ValueRepr};

use super::{
    AssertOps, CodegenError, EmittedFrames, IntrinsicReshape, IntrinsicTargets, LocalSlots,
    MemTypes, MockStateCx, OpDispatch, ReturnMode, UnitMainBody, VariantTags,
};

/// The six compile-time resolution maps every user-fn body lowers through — the
/// intrinsic targets, interface dispatch, ambient `Assert::*` ops, variant tags,
/// the FS4 `Memory` turbofish type-width map, and the intrinsic-body operand
/// reshape map (`Floor::address_at`'s `base.offset` projection) — bundled so the
/// emit signatures stay under the argument-count lint. This is the path that
/// emits the arena / alloc fns, the sole callers of a reshaping leaf; every other
/// emit path threads `EMPTY_RESHAPE`. (The R2d match-arm tag map moved into the
/// lowering pass at LC2.)
pub(super) type BodyMaps<'a> = (
    &'a IntrinsicTargets,
    &'a OpDispatch,
    AssertOps,
    &'a VariantTags,
    &'a MemTypes,
    &'a IntrinsicReshape,
    Option<&'a super::tick::TickSites>,
);

/// One user-defined `fn` the driver discovered as a (transitive) callee of the
/// entry body, ready for codegen: its resolved [`FnId`], its lowered Floor IR
/// body, that body's source text (for recovering literal values from spans), and
/// its parameter types in declaration order — read manifestly off the signature,
/// never inferred — and its return type (`ret`), whose crossing shape codegen
/// reads the same way (FC-a: a record returns its flattened word sequence).
pub struct UserFn<'a> {
    /// The resolved handle of the function declaration.
    pub fn_id: FnId,
    /// The lowered Floor IR of the function's body block.
    pub body: &'a floor_ir::Body,
    /// The body's source text.
    pub src: &'a str,
    /// The parameter types, in declaration order.
    pub params: &'a [Ty],
    /// The function's return type (FS4). `Ty::Unit` returns void (the pre-FS4
    /// frame); a value type (`Int`, or a floor newtype handle like `Region`) makes
    /// the emitted function return that value — its body's tail expression — so a
    /// value-returning callee (`roundtrip`) works.
    pub ret: Ty,
    /// The [`LocalId`] the first parameter binds to. `0` for an ordinary user fn
    /// (parameters are the first locals). A **bundled mock op fn** (E5) is
    /// resolved with the effect's `test { }` items (state fields, seeds, ops)
    /// bound as an outer frame first, so its own parameters start at
    /// `LocalId(item_count)` — the driver supplies that base so `msg` in
    /// `fn info(msg)` binds to the local its body references, above the state
    /// fields' locals (`entries` = `LocalId(0)`).
    pub param_base: u32,
}

/// The Cranelift value list one CkLang type crosses a `fn` boundary as — the
/// value-type ABI (`plan_values_02.md` §4/§4a), selected on the value's
/// **shape/width from the settled snapshots, never a type name**:
///
/// - a **`newtype`** is its declared representation's words held flat — a
///   `String` and a `List` alike are the `(position, len)` pair their one
///   `Types.ck` declaration spells;
/// - a declared **scalar leaf** (every int width, the `f*` float family,
///   `Bool`/`bit`/`byte`/`Char`) is its genuine machine width via the one
///   generic `(float, size)` law — never an i64 flatten;
/// - a **record** is its fully flattened ordered word sequence (FC-a) — the
///   shared [`RecordLayouts`] row's `RecordLayout`, expanded through
///   [`super::value::repr_types`] (a scalar field one word, a `String` field
///   two, a nested record its own flattened slots — recursively);
/// - a **mixed** (payload-carrying) union is its tagged-record frame's word
///   sequence (FC-b — the same `RecordLayouts` row, since `data` is sugar); an
///   **all-bare** `data` union is its one P2.3 tag word;
/// - a floor **newtype handle** (`Region` / `Handle<T>`) and a cross-module /
///   unresolved type name (`Unknown`) are one pointer-width word.
///
/// Total by construction: selection is on the two `TypeId`-keyed snapshots
/// (`leafs`, `record_layouts`) and the value shape, so there is no "outside the
/// frame" refusal — the last-resort one word is the honest crossing of a
/// row-less handle.
fn abi_types(
    ty: &Ty,
    pointer: Type,
    leafs: &ck_hir::LeafReprs,
    record_layouts: &RecordLayouts,
) -> Vec<Type> {
    match ty {
        Ty::Nominal { id, args } if args.is_empty() => {
            if let Some(repr) = leafs.get(*id) {
                vec![super::value::clif_type(ClifRepr::of_leaf(repr))]
            } else if let Some(layout) = record_layouts.get(id) {
                super::value::repr_types(&ValueRepr::Record(Arc::clone(layout)), pointer)
            } else {
                vec![pointer]
            }
        }
        // A generic nominal with a layout row — a record whose fields are all
        // concrete (the phantom-parameter law, `ActorRef<T>`) — crosses as its
        // flattened words like any record; any other generic nominal keeps the
        // one-word handle shape.
        Ty::Nominal { id, .. } => {
            if let Some(layout) = record_layouts.get(id) {
                super::value::repr_types(&ValueRepr::Record(Arc::clone(layout)), pointer)
            } else {
                vec![pointer]
            }
        }
        // A **mixed** (payload-carrying) union crosses by value as its
        // tagged-record frame's word sequence (FC-b — the shared `RecordLayouts`
        // row `data`-is-sugar makes a union frame a record); an **all-bare**
        // union keeps its one P2.3 tag word; and an `or`-union across families
        // (UN1) crosses as its STRUCTURAL tagged frame, resolved through the
        // very same [`ck_lower::layout`] type-side law the value side uses
        // ([`super::value::abi_layout_at`]) — held to one law here because a
        // signature that disagreed with the argument it is handed is a verifier
        // error, not a diagnostic.
        Ty::Union(_) => super::value::union_abi_types(ty, pointer, leafs, record_layouts),
        // A **tuple** crosses as its components' words in order, fully flattened
        // (FC-a, the positional spelling): the SAME law a record crosses by,
        // applied to the components the `Ty::Tuple` carries inline. Recursing on
        // `abi_types` itself reuses every component rule (a scalar its genuine
        // width, a `String` its pair, a nested record / tuple its own flattened
        // slots) — no parallel resolver, selection on shape never a name. A
        // named tuple (`Ty::NamedTuple`, T-3) crosses identically — labels are
        // naming, layout is positional.
        Ty::Tuple(components) => components
            .iter()
            .flat_map(|c| abi_types(c, pointer, leafs, record_layouts))
            .collect(),
        Ty::NamedTuple(components) => components
            .iter()
            .flat_map(|(_, c)| abi_types(c, pointer, leafs, record_layouts))
            .collect(),
        _ => vec![pointer],
    }
}

/// Whether `ty` crosses a parameter boundary **by reference** — a monomorphic
/// nominal whose [`RecordLayouts`] row is the FC-a declared-record crossing
/// (the actor record is one). A `newtype`'s flat row is not: a `String` /
/// `List` parameter crosses as its `(position, len)` words, which is what
/// [`Crossing::Flat`] means, so no id list is needed to exempt it. Tuples and
/// unions have no nominal row here and keep their flatten.
fn is_byref_record_param(ty: &Ty, record_layouts: &RecordLayouts) -> bool {
    if let Ty::Nominal { id, .. } = ty {
        // The row's own [`Crossing`] separates FC-a records (by-ref) from FC-b
        // union/variant frames and flat descriptors (by-value) — one table, one
        // discriminator.
        return record_layouts.get(id).is_some_and(|l| l.by_ref());
    }
    false
}

/// The Cranelift value list one **parameter** type occupies: a by-reference
/// record ([`is_byref_record_param`]) is ONE pointer word — its base — and
/// every other shape reuses [`abi_types`] (the by-value law).
fn param_abi_types(
    ty: &Ty,
    pointer: Type,
    leafs: &ck_hir::LeafReprs,
    record_layouts: &RecordLayouts,
) -> Vec<Type> {
    if is_byref_record_param(ty, record_layouts) {
        return vec![pointer];
    }
    abi_types(ty, pointer, leafs, record_layouts)
}

/// The Cranelift return value list a user fn's return type lowers to: `Unit` is
/// void (an empty list), and every other type reuses [`abi_types`] — a scalar
/// one word, a **record** its fully flattened word sequence (FC-a), a floor
/// newtype handle one pointer word. A record-returning fn (`swap -> Point`)
/// returns its flattened slots; the `Unit` callees return nothing, unchanged.
fn ret_types(
    ret: &Ty,
    pointer: Type,
    leafs: &ck_hir::LeafReprs,
    record_layouts: &RecordLayouts,
) -> Vec<Type> {
    if matches!(ret, Ty::Unit) {
        return Vec::new();
    }
    abi_types(ret, pointer, leafs, record_layouts)
}

/// Build a user function's Cranelift signature from its parameter + return
/// types: each expands to its [`abi_types`] value list (a record to its
/// flattened word sequence, FC-a), read against the body's settled snapshots.
fn user_fn_signature(module: &ObjectModule, pointer: Type, uf: &UserFn<'_>) -> Signature {
    let mut sig = module.make_signature();
    let leafs = uf.body.leaf_reprs();
    let record_layouts = uf.body.record_layouts();
    // A by-value return too wide for the register file crosses through a hidden
    // leading **return-area pointer**: the caller-allocated result frame the
    // callee stores its words through, returning void. Otherwise the return
    // rides back in registers as its flattened words.
    let ret_area = super::value::ret_area_words(uf.body, &uf.ret, pointer);
    if ret_area.is_some() {
        sig.params.push(AbiParam::new(pointer));
    }
    for ty in uf.params {
        for ct in param_abi_types(ty, pointer, leafs, record_layouts) {
            sig.params.push(AbiParam::new(ct));
        }
    }
    if ret_area.is_none() {
        for ct in ret_types(&uf.ret, pointer, leafs, record_layouts) {
            sig.returns.push(AbiParam::new(ct));
        }
    }
    sig
}

/// Declare then define every discovered user function into `module`, returning
/// the `FnId → FuncId` map call sites resolve through.
///
/// Two passes so a user fn may call any other user fn regardless of source
/// order: pass one declares all functions (`Linkage::Local`), building the map;
/// pass two defines each body with the whole map already in hand.
/// `alloc` is the FS-test codegen-tier alloc retarget: the CkLang
/// `Arena::alloc`'s [`FnId`] (resolved to its declared [`FuncId`] once pass
/// one has run, so every body — including `Arena::alloc`'s own — emits with
/// the target in hand), or `None` where no test floor is armed (a
/// codegen-tier allocation there errors honestly — FS8).
pub(super) fn emit_user_fns(
    module: &mut ObjectModule,
    pointer: Type,
    user_fns: &[UserFn<'_>],
    maps: BodyMaps<'_>,
    op_cx: &HashMap<FnId, MockStateCx>,
    alloc: Option<FnId>,
) -> Result<(HashMap<FnId, FuncId>, EmittedFrames), CodegenError> {
    // A fn reachable through more than one discovery source — e.g. `Arena::alloc`
    // reached BOTH from the entry body (a list literal's allocation) and from the
    // arena unit — appears in the merged `user_fns` list more than once. Emit each
    // `FnId` exactly once so its `ck_user_fn_<id>` symbol is declared/defined once.
    let mut seen = HashSet::new();
    let unique: Vec<&UserFn<'_>> = user_fns.iter().filter(|uf| seen.insert(uf.fn_id)).collect();
    let mut ids = HashMap::new();
    for uf in &unique {
        let sig = user_fn_signature(module, pointer, uf);
        let func_id = module
            .declare_function(&user_fn_symbol(uf.fn_id), Linkage::Local, &sig)
            .map_err(|e| CodegenError::Backend(e.to_string()))?;
        ids.insert(uf.fn_id, func_id);
    }
    let alloc_target = match alloc {
        Some(fn_id) => Some(*ids.get(&fn_id).ok_or_else(|| {
            CodegenError::Backend(
                "armed alloc target was not among the emitted user fns".to_owned(),
            )
        })?),
        None => None,
    };
    let empty = MockStateCx::default();
    let mut frames = EmittedFrames::new();
    for uf in &unique {
        // A mock op fn (E3) reads its effect's state fields as bare siblings, so
        // its body lowers with that effect's field access cx; any other user fn
        // touches no mock state (the empty default).
        let cx = op_cx.get(&uf.fn_id).unwrap_or(&empty);
        let frame = emit_user_fn_body(module, pointer, uf, &ids, maps, (cx, alloc_target))?;
        frames.insert(uf.fn_id, frame);
    }
    Ok((ids, frames))
}

/// The private local symbol a user function lowers to. `Linkage::Local`, so the
/// per-`FnId` name never clashes across binaries.
fn user_fn_symbol(fn_id: FnId) -> String {
    format!("ck_user_fn_{}", fn_id.0)
}

/// Define one user function's body: create the entry block with block params
/// matching the signature ABI, bind each parameter to its block-param value list
/// (`LocalId(i)` is the `i`-th parameter — the resolver binds params first, in
/// order), walk the body for effect, and return void.
fn emit_user_fn_body(
    module: &mut ObjectModule,
    pointer: Type,
    uf: &UserFn<'_>,
    user_fns: &HashMap<FnId, FuncId>,
    maps: BodyMaps<'_>,
    cx: (&MockStateCx, Option<FuncId>),
) -> Result<u32, CodegenError> {
    let (mock, alloc_target) = cx;
    let (intrinsics, dispatch, asserts, variants, mem_types, reshape, ticks) = maps;
    let sig = user_fn_signature(module, pointer, uf);
    let func_id = user_fns[&uf.fn_id];
    let mut ctx = module.make_context();
    ctx.func.signature = sig;
    let mut fb_ctx = FunctionBuilderContext::new();
    {
        let mut fb = FunctionBuilder::new(&mut ctx.func, &mut fb_ctx);
        let entry = fb.create_block();
        fb.append_block_params_for_function_params(entry);
        fb.switch_to_block(entry);
        fb.seal_block(entry);
        let (mut locals, ret_area) = bind_params(&mut fb, entry, uf, pointer);
        let inputs = UnitMainBody {
            body: uf.body,
            src: uf.src,
            intrinsics,
            dispatch,
            user_fns,
            asserts,
            variants,
            mem_types,
            active_fn: Some(uf.fn_id), // per-stamp width key; falls back to `(span, None)`
            reshape,
            pointer,
            mock,
            ticks,
            // A user fn never checks the boundary — its CALLER checks the
            // cell after the call (LC10's error-return transform).
            crash: super::raise::CrashSink::None,
            alloc_target,
            // The hidden return-area pointer for a too-wide by-value return
            // (`bind_params` skimmed it off the leading block param); the
            // `ValueWords` return stores its flattened words through it.
            ret_area,
        };
        // The return convention, selected on the return type's crossing shape
        // (never a name): `Unit` runs the tail for effect and returns void; a
        // **multi-word by-value** return (a record's flattened words, or a
        // `String`'s `(ptr, len)` pair) returns its flattened word sequence
        // ([`ret_flat_words`]); every other value type is the one-word `ValueWord`.
        let mode = if matches!(uf.ret, Ty::Unit) {
            ReturnMode::UnitVoid
        } else if super::value::ret_flat_words(uf.body, &uf.ret, pointer).is_some() {
            ReturnMode::ValueWords
        } else {
            ReturnMode::ValueWord
        };
        super::emit_cfg_body(&mut fb, module, &inputs, &mut locals, mode)?;
        fb.finalize();
    }
    module
        .define_function(func_id, &mut ctx)
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    let frame = measured_frame(&ctx, uf.fn_id)?;
    module.clear_context(&mut ctx);
    Ok(frame)
}

/// The machine frame Cranelift laid down for the function `ctx` has just
/// compiled — the ONLY honest source for it (see [`super::frames`]).
///
/// Absent is an ERROR, never a zero: a missing measurement is not a measurement
/// of nothing, and a fabricated `0` would make every reconciliation that reads
/// it agree by construction.
fn measured_frame(ctx: &cranelift_codegen::Context, fn_id: FnId) -> Result<u32, CodegenError> {
    ctx.compiled_code()
        .and_then(|c| c.buffer.frame_layout())
        .map(|l| l.frame_to_fp_offset)
        .ok_or_else(|| {
            CodegenError::Backend(format!(
                "no frame layout after compiling ck_user_fn_{}",
                fn_id.0
            ))
        })
}

/// Bind each parameter to the block-param values it occupies: parameter `i` is
/// `LocalId(i)`, and its value list is the next `param_abi_types(param).len()`
/// block params. A `String` claims two (ptr, len); an `Int` one. A **record**
/// arrives BY REFERENCE (the region law, §8 step 5): its one pointer word is
/// bound directly as the record local's base, so the callee projects — and
/// `with mut`-stores — the CALLER's memory. Tuples / mixed unions still arrive
/// as flattened words repacked into a fresh frame.
fn bind_params(
    fb: &mut FunctionBuilder,
    entry: cranelift_codegen::ir::Block,
    uf: &UserFn<'_>,
    pointer: Type,
) -> (LocalSlots, Option<Value>) {
    let block_params: Vec<Value> = fb.block_params(entry).to_vec();
    let leafs = uf.body.leaf_reprs();
    let record_layouts = uf.body.record_layouts();
    let mut locals = LocalSlots::new();
    // A too-wide by-value return prepends the hidden return-area pointer as the
    // FIRST block param — no user local binds it; the parameter cursor starts
    // past it, and the `Return` stores the record's words through it.
    let (mut cursor, ret_area) = match super::value::ret_area_words(uf.body, &uf.ret, pointer) {
        Some(_) => (1usize, Some(block_params[0])),
        None => (0usize, None),
    };
    for (i, ty) in uf.params.iter().enumerate() {
        let width = param_abi_types(ty, pointer, leafs, record_layouts).len();
        let words = &block_params[cursor..cursor + width];
        let local = LocalId(uf.param_base + u32::try_from(i).unwrap_or(u32::MAX));
        // The region law (§8 step 5): a by-reference record param's ONE word IS
        // the record's base — bound directly, no repack, so field projections
        // and in-place `with mut` stores address the CALLER's memory.
        if is_byref_record_param(ty, record_layouts) {
            locals.insert(local, words.to_vec());
        } else if let Some(layout) = super::value::abi_layout_at(uf.body, ty) {
            let base = super::value::emit_frame_addr(fb, pointer, layout.size);
            for ((off, _ty), &value) in super::value::record_flat_words(&layout, pointer)
                .iter()
                .zip(words)
            {
                fb.ins().store(MemFlagsData::trusted(), value, base, *off);
            }
            locals.insert(local, vec![base]);
        } else {
            locals.insert(local, words.to_vec());
        }
        cursor += width;
    }
    (locals, ret_area)
}

/// Emit one call argument onto the flat Cranelift value list — the boundary
/// **flatten** half (FC-a): a **record** argument crosses as its fields' words
/// in order (one `Load` per flattened slot off the record's frame base), read
/// from the shared [`RecordLayouts`]; every other argument goes through the
/// shared [`super::emit_arg`] (a `String` its `(ptr, len)` pair, an `Int` one
/// word, a `Ref` to a local its bound words). Selection is on the arg's
/// recorded type shape, never a name.
pub(super) fn emit_call_arg(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    arg: ExprId,
    out: &mut Vec<Value>,
) -> Result<(), CodegenError> {
    if let Some(ty) = inputs.body.type_of(arg) {
        // The region law (§8 step 5): a record argument crosses BY REFERENCE —
        // its base word, verbatim — so the callee's receiver IS this record.
        if is_byref_record_param(ty, inputs.body.record_layouts()) {
            let base = super::value::emit_scalar_value(fb, module, inputs, locals, arg)?;
            out.push(base);
            return Ok(());
        }
        // Tuples / mixed unions keep the by-value flatten (sealed values).
        if let Some(layout) = super::value::abi_layout_at(inputs.body, ty) {
            let base = super::value::emit_scalar_value(fb, module, inputs, locals, arg)?;
            for (off, wty) in super::value::record_flat_words(&layout, inputs.pointer) {
                out.push(fb.ins().load(wty, MemFlagsData::trusted(), base, off));
            }
            return Ok(());
        }
    }
    super::emit_arg(fb, module, inputs, locals, arg, out)
}

/// Lower a call to a user function: emit its arguments to a flat value list
/// (records flatten to their fields' words, [`emit_call_arg`]), then call the
/// pre-declared `FuncId`. A `Unit` callee's (absent) result is discarded.
pub(super) fn emit_user_call(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    fn_id: FnId,
    (call_id, args): (ExprId, &[ExprId]),
) -> Result<(), CodegenError> {
    let func_id = inputs.user_fns[&fn_id];
    let mut arg_vals = Vec::new();
    // A too-wide by-value return still demands its hidden leading return-area
    // pointer even in effect position (the result is discarded, but the ABI
    // frame must match): allocate a throwaway result frame and pass its base.
    if let Some((base, _)) = super::value::emit_return_area(
        fb,
        inputs.body,
        inputs.body.type_of(call_id),
        inputs.pointer,
    ) {
        arg_vals.push(base);
    }
    for &arg in args {
        emit_call_arg(fb, module, inputs, locals, arg, &mut arg_vals)?;
    }
    let func_ref = module.declare_func_in_func(func_id, fb.func);
    fb.ins().call(func_ref, &arg_vals);
    Ok(())
}

/// Lower a call to a **value-returning** user fn, returning the call's value —
/// the value-position twin of [`emit_user_call`]. Arguments flatten through the
/// same [`emit_call_arg`]. A one-word return is that word; a **record** return
/// (FC-a) arrives as its flattened words — the caller **repacks** them into a
/// fresh frame (the boundary's return-side unpack) and yields the frame's base
/// pointer, so the caller projects the returned record's fields off its own
/// frame. `call_id` supplies the call's recorded result type (the record row).
pub(super) fn emit_user_call_value(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    fn_id: FnId,
    (call_id, args): (ExprId, &[ExprId]),
) -> Result<Value, CodegenError> {
    let func_id = inputs.user_fns[&fn_id];
    let ret_ty = inputs.body.type_of(call_id);
    // A too-wide by-value return crosses through a caller-allocated return area
    // passed as the hidden leading argument; its base IS the returned record's
    // frame (the callee stored the words there), bound directly with no repack.
    let area = super::value::emit_return_area(fb, inputs.body, ret_ty, inputs.pointer);
    let mut arg_vals = Vec::new();
    if let Some((base, _)) = &area {
        arg_vals.push(*base);
    }
    for &arg in args {
        emit_call_arg(fb, module, inputs, locals, arg, &mut arg_vals)?;
    }
    let func_ref = module.declare_func_in_func(func_id, fb.func);
    let call = fb.ins().call(func_ref, &arg_vals);
    if let Some((base, _)) = area {
        return Ok(base);
    }
    let results = fb.inst_results(call).to_vec();
    // A RECORD return always repacks into a caller frame — even a single flat
    // word (a one-field record like `ActorRef { id: u8 }`): the call's value
    // is the record's base pointer, never its raw field word, so a binder /
    // projection reads it by the one frame law. Only a non-record single
    // result (a scalar, a handle word) is the value itself.
    let record_ret = ret_ty
        .and_then(|ty| super::value::abi_layout_at(inputs.body, ty))
        .is_some();
    if !record_ret && let [value] = results.as_slice() {
        return Ok(*value);
    }
    // A record-returning callee that fit the register file yields its flattened
    // words; repack them into a fresh caller frame and yield the base pointer. A
    // **String** return (two flat `(ptr, len)` words — NOT a frame value) never
    // reaches this single-`Value` path: it is consumed word-for-word through
    // [`super::call::emit_call_words`], the multi-word twin.
    super::value::repack_register_words(
        fb,
        inputs.body,
        ret_ty,
        inputs.pointer,
        &results,
        inputs.body.expr(call_id).span,
    )
}

#[cfg(test)]
#[path = "user_fn_tests.rs"]
mod tests;
