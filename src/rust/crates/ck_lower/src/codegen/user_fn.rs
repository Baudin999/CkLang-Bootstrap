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
//! values — an `Int` is one `i64`, and a 0-parameter function is simply the
//! `n = 0` case. There is no separate parameterless path.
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
use ck_types::{Primitive, Ty};

use crate::floor_ir::{self, ExprId};

use super::{
    AssertOps, CodegenError, IntrinsicTargets, LocalSlots, MockStateCx, OpDispatch, UnitMainBody,
    VariantTags,
};

/// The four compile-time resolution maps every user-fn body lowers through — the
/// intrinsic targets, interface dispatch, ambient `Assert::*` ops, and variant
/// tags — bundled so the emit signatures stay under the argument-count lint.
type BodyMaps<'a> = (
    &'a IntrinsicTargets,
    &'a OpDispatch,
    AssertOps,
    &'a VariantTags,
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
/// argument's materialization); an `Int` is one `i64`. Any other type is outside
/// this slice's frame — the driver rejects records / collections / etc. before
/// codegen, so reaching here with one is a defensive backend error.
fn abi_types(ty: &Ty, pointer: Type) -> Result<Vec<Type>, CodegenError> {
    match ty {
        Ty::String | Ty::EmptyString => Ok(vec![pointer, pointer]),
        Ty::Primitive(Primitive::Int | Primitive::I64) => Ok(vec![types::I64]),
        other => Err(CodegenError::Backend(format!(
            "user-fn parameter type outside the S1 frame (String / Int only): {other:?}"
        ))),
    }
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
    for ty in uf.params {
        for ct in abi_types(ty, pointer)? {
            sig.params.push(AbiParam::new(ct));
        }
    }
    Ok(sig)
}

/// Declare then define every discovered user function into `module`, returning
/// the `FnId → FuncId` map call sites resolve through.
///
/// Two passes so a user fn may call any other user fn regardless of source
/// order: pass one declares all functions (`Linkage::Local`), building the map;
/// pass two defines each body with the whole map already in hand.
pub(super) fn emit_user_fns(
    module: &mut ObjectModule,
    pointer: Type,
    user_fns: &[UserFn<'_>],
    maps: BodyMaps<'_>,
    op_cx: &HashMap<FnId, MockStateCx>,
) -> Result<HashMap<FnId, FuncId>, CodegenError> {
    let mut ids = HashMap::new();
    for uf in user_fns {
        let sig = user_fn_signature(module, pointer, uf)?;
        let func_id = module
            .declare_function(&user_fn_symbol(uf.fn_id), Linkage::Local, &sig)
            .map_err(|e| CodegenError::Backend(e.to_string()))?;
        ids.insert(uf.fn_id, func_id);
    }
    let empty = MockStateCx::default();
    for uf in user_fns {
        // A mock op fn (E3) reads its effect's state fields as bare siblings, so
        // its body lowers with that effect's field access cx; any other user fn
        // touches no mock state (the empty default).
        let cx = op_cx.get(&uf.fn_id).unwrap_or(&empty);
        emit_user_fn_body(module, pointer, uf, &ids, maps, cx)?;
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
    mock: &MockStateCx,
) -> Result<(), CodegenError> {
    let (intrinsics, dispatch, asserts, variants) = maps;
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
        let locals = bind_params(&fb, entry, uf, pointer)?;
        let inputs = UnitMainBody {
            body: uf.body,
            src: uf.src,
            intrinsics,
            dispatch,
            user_fns,
            asserts,
            variants,
            pointer,
            mock,
        };
        super::emit_effect(&mut fb, module, &inputs, &locals, uf.body.root())?;
        fb.ins().return_(&[]);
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
        let width = abi_types(ty, pointer)?.len();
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
