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
//! `(position, len)` pair, a scalar its genuine machine width, a **record** its
//! fully flattened word sequence (FC-a — flattened at the caller, repacked at
//! the callee), a floor handle one word. `Unit` is void; a 0-parameter fn is
//! the `n = 0` case. There is no separate parameterless / by-pointer path.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use cranelift_codegen::ir::{AbiParam, InstBuilder, MemFlags, Signature, Type, Value, types};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
use cranelift_module::{FuncId, Linkage, Module};
use cranelift_object::ObjectModule;

use ck_hir::{FnId, LocalId};
use ck_types::Ty;

use ck_lower::floor_ir::{self, ExprId};
use ck_lower::layout::{ClifRepr, RecordLayouts, ValueRepr};

use super::{
    AssertOps, CodegenError, IntrinsicReshape, IntrinsicTargets, LocalSlots, MemTypes, MockStateCx,
    OpDispatch, ReturnMode, UnitMainBody, VariantTags,
};

/// The six compile-time resolution maps every user-fn body lowers through — the
/// intrinsic targets, interface dispatch, ambient `Assert::*` ops, variant tags,
/// the FS4 `Memory` turbofish type-width map, and the intrinsic-body operand
/// reshape map (`Floor::handle_at`'s `base.offset` projection) — bundled so the
/// emit signatures stay under the argument-count lint. This is the path that
/// emits the arena / alloc fns, the sole callers of a reshaping leaf; every other
/// emit path threads `EMPTY_RESHAPE`. (The R2d match-arm tag map moved into the
/// lowering pass at LC2.)
type BodyMaps<'a> = (
    &'a IntrinsicTargets,
    &'a OpDispatch,
    AssertOps,
    &'a VariantTags,
    &'a MemTypes,
    &'a IntrinsicReshape,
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
/// - a `String` is the `(position, len)` pair (two pointer-width words);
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
    string_ids: (Option<ck_hir::TypeId>, Option<ck_hir::TypeId>),
) -> Vec<Type> {
    // `String`/`EmptyString` cross as the `(position, len)` pair — recognized by
    // the well-known id (values V4, owned debt #3), never a name (arch-test R5).
    // Checked first: `String` is a generic nominal, so it would otherwise miss
    // the args-empty scalar arm below.
    if let Ty::Nominal { id, .. } = ty
        && (Some(*id) == string_ids.0 || Some(*id) == string_ids.1)
    {
        return vec![pointer, pointer];
    }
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
        // A **mixed** (payload-carrying) union crosses by value as its
        // tagged-record frame's word sequence (FC-b — the shared `RecordLayouts`
        // row `data`-is-sugar makes a union frame a record); an **all-bare**
        // union has no row and keeps its one P2.3 tag word.
        Ty::Union(_) => super::value::abi_layout_of(ty, record_layouts).map_or_else(
            || vec![types::I64],
            |layout| super::value::repr_types(&ValueRepr::Record(Arc::clone(layout)), pointer),
        ),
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
            .flat_map(|c| abi_types(c, pointer, leafs, record_layouts, string_ids))
            .collect(),
        Ty::NamedTuple(components) => components
            .iter()
            .flat_map(|(_, c)| abi_types(c, pointer, leafs, record_layouts, string_ids))
            .collect(),
        _ => vec![pointer],
    }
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
    string_ids: (Option<ck_hir::TypeId>, Option<ck_hir::TypeId>),
) -> Vec<Type> {
    if matches!(ret, Ty::Unit) {
        return Vec::new();
    }
    abi_types(ret, pointer, leafs, record_layouts, string_ids)
}

/// Build a user function's Cranelift signature from its parameter + return
/// types: each expands to its [`abi_types`] value list (a record to its
/// flattened word sequence, FC-a), read against the body's settled snapshots.
fn user_fn_signature(module: &ObjectModule, pointer: Type, uf: &UserFn<'_>) -> Signature {
    let mut sig = module.make_signature();
    let leafs = uf.body.leaf_reprs();
    let record_layouts = uf.body.record_layouts();
    let string_ids = uf.body.string_ids();
    for ty in uf.params {
        for ct in abi_types(ty, pointer, leafs, record_layouts, string_ids) {
            sig.params.push(AbiParam::new(ct));
        }
    }
    for ct in ret_types(&uf.ret, pointer, leafs, record_layouts, string_ids) {
        sig.returns.push(AbiParam::new(ct));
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
) -> Result<HashMap<FnId, FuncId>, CodegenError> {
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
    for uf in &unique {
        // A mock op fn (E3) reads its effect's state fields as bare siblings, so
        // its body lowers with that effect's field access cx; any other user fn
        // touches no mock state (the empty default).
        let cx = op_cx.get(&uf.fn_id).unwrap_or(&empty);
        emit_user_fn_body(module, pointer, uf, &ids, maps, (cx, alloc_target))?;
    }
    Ok(ids)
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
) -> Result<(), CodegenError> {
    let (mock, alloc_target) = cx;
    let (intrinsics, dispatch, asserts, variants, mem_types, reshape) = maps;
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
        let mut locals = bind_params(&mut fb, entry, uf, pointer);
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
            // A user fn never checks the boundary — its CALLER checks the
            // cell after the call (LC10's error-return transform).
            crash: super::raise::CrashSink::None,
            alloc_target,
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
    module.clear_context(&mut ctx);
    Ok(())
}

/// Bind each parameter to the block-param values it occupies: parameter `i` is
/// `LocalId(i)`, and its value list is the next `abi_types(param).len()` block
/// params. A `String` claims two (ptr, len); an `Int` one. A **record** (FC-a)
/// arrives as its flattened words — those are repacked into a fresh frame (the
/// same stack slot a record literal allocates), and the param binds the frame's
/// **base pointer** (one word), so the callee projects its fields off the frame
/// exactly as a `let`-bound record does. That is the sole boundary unpack; the
/// record-local representation inside the body is unchanged.
fn bind_params(
    fb: &mut FunctionBuilder,
    entry: cranelift_codegen::ir::Block,
    uf: &UserFn<'_>,
    pointer: Type,
) -> LocalSlots {
    let block_params: Vec<Value> = fb.block_params(entry).to_vec();
    let leafs = uf.body.leaf_reprs();
    let record_layouts = uf.body.record_layouts();
    let string_ids = uf.body.string_ids();
    let mut locals = LocalSlots::new();
    let mut cursor = 0usize;
    for (i, ty) in uf.params.iter().enumerate() {
        let width = abi_types(ty, pointer, leafs, record_layouts, string_ids).len();
        let words = &block_params[cursor..cursor + width];
        let local = LocalId(uf.param_base + u32::try_from(i).unwrap_or(u32::MAX));
        if let Some(layout) = super::value::abi_layout_at(uf.body, ty) {
            let base = super::value::emit_frame_addr(fb, pointer, layout.size);
            for ((off, _ty), &value) in super::value::record_flat_words(&layout, pointer)
                .iter()
                .zip(words)
            {
                fb.ins().store(MemFlags::trusted(), value, base, *off);
            }
            locals.insert(local, vec![base]);
        } else {
            locals.insert(local, words.to_vec());
        }
        cursor += width;
    }
    locals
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
    if let Some(ty) = inputs.body.type_of(arg)
        && let Some(layout) = super::value::abi_layout_at(inputs.body, ty)
    {
        let base = super::value::emit_scalar_value(fb, module, inputs, locals, arg)?;
        for (off, wty) in super::value::record_flat_words(&layout, inputs.pointer) {
            out.push(fb.ins().load(wty, MemFlags::trusted(), base, off));
        }
        return Ok(());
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
    args: &[ExprId],
) -> Result<(), CodegenError> {
    let func_id = inputs.user_fns[&fn_id];
    let mut arg_vals = Vec::new();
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
    let mut arg_vals = Vec::new();
    for &arg in args {
        emit_call_arg(fb, module, inputs, locals, arg, &mut arg_vals)?;
    }
    let func_ref = module.declare_func_in_func(func_id, fb.func);
    let call = fb.ins().call(func_ref, &arg_vals);
    let results = fb.inst_results(call).to_vec();
    if let [value] = results.as_slice() {
        return Ok(*value);
    }
    // A record-returning callee yields its flattened words; repack them into a
    // fresh caller frame and yield the base pointer. A **String** return (two flat
    // `(ptr, len)` words — NOT a frame value) never reaches this single-`Value`
    // path: it is consumed word-for-word through [`emit_user_call_words`], the
    // multi-word twin. A String that DID arrive here would be a genuine scalar-
    // position use of a two-word value — the honest `abi_layout_at → None`
    // Unsupported.
    let ty = inputs
        .body
        .type_of(call_id)
        .ok_or(CodegenError::Unsupported(inputs.body.expr(call_id).span))?;
    let layout = super::value::abi_layout_at(inputs.body, ty)
        .ok_or(CodegenError::Unsupported(inputs.body.expr(call_id).span))?;
    let base = super::value::emit_frame_addr(fb, inputs.pointer, layout.size);
    for ((off, _wty), &value) in super::value::record_flat_words(&layout, inputs.pointer)
        .iter()
        .zip(&results)
    {
        fb.ins().store(MemFlags::trusted(), value, base, *off);
    }
    Ok(base)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::abi_types;
    use ck_hir::{LeafRepr, LeafReprs, Symbol, TypeId};
    use ck_lower::layout::{FieldSlot, RecordLayout, RecordLayouts, ValueRepr};
    use ck_types::Ty;
    use cranelift_codegen::ir::{Type, types};

    /// The scalar fn-boundary ABI is **width-genuine** (B2): every scalar
    /// leaf crosses as its REAL Cranelift width — a narrow int is a true
    /// `I8`/`I16`/`I32`, NOT an `i64` flatten. This is the machine-checkable half
    /// of the B2 mandate (the corpus gate proves it end-to-end at runtime); if a
    /// future edit reintroduces the rejected i64-flatten ABI, this fails.
    #[test]
    fn scalar_params_cross_as_their_genuine_cranelift_width() {
        let p = types::I64; // pointer width (unused for scalar rows)
        // A snapshot with one leaf per repr under test, ids 0..n.
        let reprs: &[(u64, bool, bool)] = &[
            (8, false, false),  // u8
            (8, true, false),   // i8
            (16, false, false), // u16
            (16, true, false),  // i16
            (32, false, false), // u32
            (32, true, false),  // i32
            (64, true, false),  // i64 / Int
            (64, false, false), // u64
            (64, false, true),  // f64
            (32, false, true),  // f32
            (16, false, true),  // f16
        ];
        let mut leafs = LeafReprs::default();
        for (i, &(size, signed, float)) in reprs.iter().enumerate() {
            leafs.insert(
                TypeId(u32::try_from(i).unwrap()),
                LeafRepr {
                    size,
                    signed,
                    float,
                },
            );
        }
        let empty = RecordLayouts::new();
        let row = |i: u32| -> Vec<Type> {
            abi_types(
                &Ty::nominal(TypeId(i), vec![]),
                p,
                &leafs,
                &empty,
                (None, None),
            )
        };
        // Narrow ints keep their real width — the whole point of B2.
        assert_eq!(row(0), vec![types::I8]);
        assert_eq!(row(1), vec![types::I8]);
        assert_eq!(row(2), vec![types::I16]);
        assert_eq!(row(3), vec![types::I16]);
        assert_eq!(row(4), vec![types::I32]);
        assert_eq!(row(5), vec![types::I32]);
        // The word-width ints stay one i64 (a bare `Int` is untouched).
        assert_eq!(row(6), vec![types::I64]);
        assert_eq!(row(7), vec![types::I64]);
        // Floats keep the A5a repr (f8/f16/f32 → F32; f64 → F64).
        assert_eq!(row(8), vec![types::F64]);
        assert_eq!(row(9), vec![types::F32]);
        assert_eq!(row(10), vec![types::F32]);
    }

    /// FC-a gate 1: a record's `abi_types` is exactly its `RecordLayout`'s slot
    /// reprs, in order and fully flattened — a scalar field one word at its
    /// genuine width, a `String` field its `(position, len)` pair, and a
    /// **nested record** field its own flattened slots (recursively, owner
    /// decision 3). Proven with a two-field POD whose second field is itself a
    /// record; selection is on the layout shape, never a type name.
    #[test]
    fn record_crosses_as_its_flattened_ordered_word_sequence() {
        let p = types::I64; // pointer width
        let u8_leaf = LeafRepr {
            size: 8,
            signed: false,
            float: false,
        };
        let slot = |name, offset, repr| FieldSlot {
            name: Symbol(name),
            offset,
            repr,
        };
        // Inner record `Pair { a: Int, b: String }` — [I64, ptr, ptr].
        let inner = Arc::new(RecordLayout {
            fields: vec![slot(0, 0, ValueRepr::Int), slot(1, 8, ValueRepr::Str)],
            size: 24,
        });
        // Outer `Outer { tag: u8, pair: Pair }` — the nested record field
        // flattens into the inner's slots: [I8, I64, ptr, ptr].
        let outer = Arc::new(RecordLayout {
            fields: vec![
                slot(2, 0, ValueRepr::Scalar(u8_leaf)),
                slot(3, 1, ValueRepr::Record(Arc::clone(&inner))),
            ],
            size: 25,
        });
        let mut layouts = RecordLayouts::new();
        layouts.insert(TypeId(10), Arc::clone(&inner));
        layouts.insert(TypeId(11), Arc::clone(&outer));
        let leafs = LeafReprs::default();
        let flat = |id| {
            abi_types(
                &Ty::nominal(TypeId(id), vec![]),
                p,
                &leafs,
                &layouts,
                (None, None),
            )
        };

        // A flat record is exactly its slot reprs, in order.
        assert_eq!(flat(10), vec![types::I64, p, p]);
        // A nested record is fully flattened, its nested slots inlined in order.
        assert_eq!(flat(11), vec![types::I8, types::I64, p, p]);
        // `ret_types` of a record is the same flattened list (a `Unit` is void).
        assert_eq!(
            super::ret_types(
                &Ty::nominal(TypeId(11), vec![]),
                p,
                &leafs,
                &layouts,
                (None, None)
            ),
            vec![types::I8, types::I64, p, p],
        );
    }
}
