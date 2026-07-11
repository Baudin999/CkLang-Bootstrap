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
//! **One uniform mechanism for n≥0 parameters** (the project owner's hard
//! constraint): a `String` parameter is the `(ptr, len)` pair — two Cranelift
//! values — an `Int` is one `i64`, a **float** (A5a) is one native float word,
//! and a 0-parameter function is simply the `n = 0` case. There is no separate
//! parameterless path.
//!
//! Return values are out of this slice's frame: a user callee returns `Unit`
//! (the driver rejects any other return type before codegen), so the emitted
//! function returns void and a call discards nothing.

use std::collections::HashMap;

use cranelift_codegen::ir::{AbiParam, InstBuilder, Signature, Type, types};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
use cranelift_module::{FuncId, Linkage, Module};
use cranelift_object::ObjectModule;

use ck_hir::{FnId, LocalId};
use ck_types::Ty;

use ck_lower::floor_ir::{self, ExprId};
use ck_lower::layout::ClifRepr;

use super::{
    AssertOps, CodegenError, IntrinsicTargets, LocalSlots, MemTypes, MockStateCx, OpDispatch,
    ReturnMode, UnitMainBody, VariantTags,
};

/// The five compile-time resolution maps every user-fn body lowers through —
/// the intrinsic targets, interface dispatch, ambient `Assert::*` ops, variant
/// tags, and the FS4 `Memory` turbofish type-width map — bundled so the emit
/// signatures stay under the argument-count lint. (The R2d match-arm tag map
/// moved into the lowering pass at LC2.)
type BodyMaps<'a> = (
    &'a IntrinsicTargets,
    &'a OpDispatch,
    AssertOps,
    &'a VariantTags,
    &'a MemTypes,
);

/// One user-defined `fn` the driver discovered as a (transitive) callee of the
/// entry body, ready for codegen: its resolved [`FnId`], its lowered Floor IR
/// body, that body's source text (for recovering literal values from spans), and
/// its parameter types in declaration order — read manifestly off the signature,
/// never inferred. The return type is not carried: the driver has already
/// verified it is `Unit` (this slice's frame).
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

/// The Cranelift value list one CkLang parameter type lowers to: a `String` is
/// the `(ptr, len)` pair (two pointer-width values, matching a `String` literal
/// argument's materialization); **every scalar leaf** — int OR float — crosses
/// as its genuine Cranelift width (B2); a bare-variant `data` union is its one
/// tag word. Any other type is outside this slice's frame — the driver rejects
/// records / collections / etc. before codegen, so reaching here with one is a
/// defensive backend error. `leafs` is the body's settled snapshot: a leaf
/// nominal is recognized by its `TypeId`, never a name.
fn abi_types(ty: &Ty, pointer: Type, leafs: &ck_hir::LeafReprs) -> Result<Vec<Type>, CodegenError> {
    match ty {
        Ty::String | Ty::EmptyString => Ok(vec![pointer, pointer]),
        // B2: ONE generic scalar rule — a declared scalar leaf (the int widths,
        // the whole `f*` float family, `Bool`/`bit`/`byte`/`Char`) crosses the
        // boundary as its genuine machine width via the single generic
        // `(float, size)` law ([`ClifRepr::of_leaf`] →
        // [`super::value::clif_type`]) — never an i64 flatten, never a `match
        // type_name`. A scalar crossing is a Cranelift value-passing (ABI)
        // concern, not a new floor leaf.
        Ty::Nominal { id, args } if args.is_empty() && leafs.get(*id).is_some() => {
            let repr = leafs.get(*id).ok_or_else(|| {
                CodegenError::Backend("leaf id vanished from the settled snapshot".to_owned())
            })?;
            Ok(vec![super::value::clif_type(ClifRepr::of_leaf(repr))])
        }
        // A **bare-variant `data`** parameter (`c: Color`, lifted to a `Union` of
        // its cases) is its P2.3 tag — one `i64` word (R2d), no matter how many
        // cases it has, since the caller passes a variant reference as an `iconst`
        // tag. Payload-carrying variants are out of the whole frame (no payload
        // layout yet), so a union parameter here is always a bare-variant enum
        // passed as its tag word.
        Ty::Union(_) => Ok(vec![types::I64]),
        // A floor **newtype handle** — `Region` / `Handle<T>` (FS4) — is one
        // pointer-width word (an address). A cross-module type name that the
        // current type-position resolution leaves as `Ty::Unknown` (`usize`,
        // `Memory::Region`) is likewise a single word here. Record params are NOT
        // in the S1/FS4 frame, so a multi-word nominal never reaches codegen.
        Ty::Nominal { .. } | Ty::Unknown => Ok(vec![pointer]),
        other => Err(CodegenError::Backend(format!(
            "user-fn parameter type outside the S1/FS4 frame (String / Int / floor handle): {other:?}"
        ))),
    }
}

/// The Cranelift return value list a user fn's return type lowers to: `Unit` is
/// void (an empty list), and every other type reuses [`abi_types`] (an `Int` →
/// one `i64`, a **float** → one native float word (A5a), a floor newtype handle →
/// one pointer word). FS4's value-returning user fns (`roundtrip -> Int`) return
/// one word; the pre-FS4 `Unit` callees return nothing, unchanged.
fn ret_types(
    ret: &Ty,
    pointer: Type,
    leafs: &ck_hir::LeafReprs,
) -> Result<Vec<Type>, CodegenError> {
    if matches!(ret, Ty::Unit) {
        return Ok(Vec::new());
    }
    abi_types(ret, pointer, leafs)
}

/// Build a user function's Cranelift signature from its parameter types: each
/// parameter expands to its [`abi_types`] value list. The function returns `Unit`
/// (this slice's frame), so it carries no return values.
fn user_fn_signature(
    module: &ObjectModule,
    pointer: Type,
    uf: &UserFn<'_>,
) -> Result<Signature, CodegenError> {
    let mut sig = module.make_signature();
    let leafs = uf.body.leaf_reprs();
    for ty in uf.params {
        for ct in abi_types(ty, pointer, leafs)? {
            sig.params.push(AbiParam::new(ct));
        }
    }
    for ct in ret_types(&uf.ret, pointer, leafs)? {
        sig.returns.push(AbiParam::new(ct));
    }
    Ok(sig)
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
    let mut ids = HashMap::new();
    for uf in user_fns {
        let sig = user_fn_signature(module, pointer, uf)?;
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
    for uf in user_fns {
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
    let (intrinsics, dispatch, asserts, variants, mem_types) = maps;
    let sig = user_fn_signature(module, pointer, uf)?;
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
        let mut locals = bind_params(&fb, entry, uf, pointer)?;
        let inputs = UnitMainBody {
            body: uf.body,
            src: uf.src,
            intrinsics,
            dispatch,
            user_fns,
            asserts,
            variants,
            mem_types,
            pointer,
            mock,
            // A user fn never checks the boundary — its CALLER checks the
            // cell after the call (LC10's error-return transform).
            crash: super::raise::CrashSink::None,
            alloc_target,
        };
        // A value-returning fn (FS4, `roundtrip -> Int`) returns its body's tail
        // value; a `Unit` fn runs its tail for effect and returns void. One
        // uniform predicate on the return type, applied at each `Return`.
        let mode = if matches!(uf.ret, Ty::Unit) {
            ReturnMode::UnitVoid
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
/// params. A `String` claims two (ptr, len); an `Int` one.
fn bind_params(
    fb: &FunctionBuilder,
    entry: cranelift_codegen::ir::Block,
    uf: &UserFn<'_>,
    pointer: Type,
) -> Result<LocalSlots, CodegenError> {
    let block_params: Vec<_> = fb.block_params(entry).to_vec();
    let mut locals = LocalSlots::new();
    let mut cursor = 0usize;
    for (i, ty) in uf.params.iter().enumerate() {
        let width = abi_types(ty, pointer, uf.body.leaf_reprs())?.len();
        let values = block_params[cursor..cursor + width].to_vec();
        let local = uf.param_base + u32::try_from(i).unwrap_or(u32::MAX);
        locals.insert(LocalId(local), values);
        cursor += width;
    }
    Ok(locals)
}

/// Lower a call to a user function: emit its arguments to a flat value list
/// (reusing the shared arg-emit path, so a `String` argument expands to its
/// `(ptr, len)` pair and a `Ref` to a local pushes that local's bound values),
/// then call the pre-declared `FuncId`. The callee returns `Unit`, so the call's
/// (absent) result is discarded.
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
        super::emit_arg(fb, module, inputs, locals, arg, &mut arg_vals)?;
    }
    let func_ref = module.declare_func_in_func(func_id, fb.func);
    fb.ins().call(func_ref, &arg_vals);
    Ok(())
}

/// Lower a call to a **value-returning** user fn (FS4), returning its single
/// result word — the value-position twin of [`emit_user_call`]. Arguments emit
/// through the same shared frame; the callee's signature (declared in
/// [`emit_user_fns`]) carries the return, so the call instruction has one result.
pub(super) fn emit_user_call_value(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    fn_id: FnId,
    args: &[ExprId],
) -> Result<cranelift_codegen::ir::Value, CodegenError> {
    let func_id = inputs.user_fns[&fn_id];
    let mut arg_vals = Vec::new();
    for &arg in args {
        super::emit_arg(fb, module, inputs, locals, arg, &mut arg_vals)?;
    }
    let func_ref = module.declare_func_in_func(func_id, fb.func);
    let call = fb.ins().call(func_ref, &arg_vals);
    match fb.inst_results(call) {
        [value] => Ok(*value),
        other => Err(CodegenError::Backend(format!(
            "value-returning user call yielded {} results, expected one",
            other.len()
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::abi_types;
    use ck_hir::{LeafRepr, LeafReprs, TypeId};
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
        let row = |i: u32| -> Vec<Type> {
            abi_types(&Ty::nominal(TypeId(i), vec![]), p, &leafs)
                .expect("scalar leaf is in the ABI frame")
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
}
