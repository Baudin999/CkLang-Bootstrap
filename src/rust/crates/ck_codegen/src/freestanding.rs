//! The **freestanding** `fn main` object emit (FS1 + FS2 + FS3) — split out of
//! the codegen root so it stays under the file-LoC cap.
//!
//! Where [`super::emit_fn_main_object`] emits a libc-linked `main` that calls the
//! `ck_rt` floor (`ck_rt_boot` / `ck_rt_exit_code`), this emits a single exported
//! `ck_entry` that references **no** libc and **no** `ck_rt` symbol — the whole
//! program in a no-libc/no-std binary (`stdlib.md` §7). The hand-asm `_start` in
//! the linked crt (`crt/ck_start.s`) calls `ck_entry` and forwards its `i64`
//! return as the `exit_group` status; the object is linked
//! `cc -nostdlib -static -no-pie <obj> ck_start.o`
//! (`ck_driver::link::link_executable_freestanding_at`), yielding an ELF with an
//! empty `NEEDED` and no undefined symbols.
//!
//! **THIN FORK.** The *only* freestanding-specific code here is (a) the `ck_entry`
//! entry wrapper (exported, returns `i64` 0, no `ck_rt`/boot/exit symbol) and (b)
//! the link-mode predicate. Everything below the entry — user-fn emission
//! ([`super::user_fn::emit_user_fns`]), the effect-dispatch walk
//! ([`super::emit_effect`]), argument/string materialization, and the syscall-leaf
//! emit — is the *same* code the libc path runs. FS1's empty body, FS2's
//! `Sys::write(1, "…")`, and FS3's `Log::info(…)` → `StdoutLog::info` →
//! `Sys::write` all flow through that shared machinery; the freestanding link is
//! chosen by [`fn_main_is_freestanding`].

use std::collections::HashMap;

use cranelift_codegen::ir::{AbiParam, InstBuilder, types};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
use cranelift_module::{Linkage, Module, default_libcall_names};
use cranelift_object::{ObjectBuilder, ObjectModule};

use ck_hir::ItemRef;

use ck_lower::floor_ir::{self, ExprId, ExprKind, Resolution};

use super::resolution;
use super::{
    AssertOps, CodegenError, IntrinsicTargets, LocalSlots, MatchArmTags, MemTypes, MockStateCx,
    OpDispatch, UnitMainBody, UserFn, VariantTags, host_isa_with,
};

/// The freestanding program entry (FS1): the symbol the hand-asm `_start` calls,
/// whose `i64` return is forwarded as the process exit code. `Linkage::Export` so
/// `_start` (a separate object) resolves it at link time.
const FREESTANDING_ENTRY_SYMBOL: &str = "ck_entry";

/// Whether a `-> Unit` `fn main` body lowers on the **freestanding** path:
/// freestanding iff *every reachable intrinsic leaf is a syscall leaf* (a
/// [`resolution::syscall_spec`] entry) and **none maps to a `ck_rt` symbol**
/// ([`resolution::intrinsic_target`]). An empty body (no leaves) is vacuously
/// freestanding — the FS1 case. This is the durable, non-body-shape predicate
/// (`stdlib.md` §8): a body that dispatches through a CkLang provider chain
/// bottoming out only in syscalls routes to `Freestanding`; one bottoming out in
/// a `ck_rt` leaf (the `stdlib_old` libc path) routes to `LibcFloor`.
///
/// The walk covers the entry `body` **and** every reachable `user_fn` body (the
/// dispatched CkLang providers the driver lowered), so a leaf reached only inside
/// a provider is seen. `dispatch` folds an interface-op callee to its provider
/// `FnId`; `intrinsics` tells an intrinsic leaf from a CkLang callee.
#[must_use]
pub fn fn_main_is_freestanding(
    body: &floor_ir::Body,
    user_fns: &[UserFn<'_>],
    dispatch: &OpDispatch,
    intrinsics: &IntrinsicTargets,
) -> bool {
    if body_has_libc_leaf(body, dispatch, intrinsics) {
        return false;
    }
    !user_fns
        .iter()
        .any(|uf| body_has_libc_leaf(uf.body, dispatch, intrinsics))
}

/// Whether any call in `body` reaches a `ck_rt`-symbol intrinsic leaf — the
/// disqualifier for the freestanding link. A syscall leaf (or a non-intrinsic
/// callee, whose own body is walked separately) is not disqualifying.
fn body_has_libc_leaf(
    body: &floor_ir::Body,
    dispatch: &OpDispatch,
    intrinsics: &IntrinsicTargets,
) -> bool {
    body.iter().any(|e| match &e.kind {
        ExprKind::Call { callee, .. } => call_is_libc_leaf(body, *callee, dispatch, intrinsics),
        _ => false,
    })
}

/// Whether a call's `callee` resolves to a **`ck_rt`-symbol** intrinsic leaf. The
/// callee is folded to a `FnId` two ways — a concrete `Item(Fn)` names it; an
/// interface `Op` folds through `dispatch` to its provider `FnId`. A registered
/// intrinsic leaf ([`IntrinsicTargets`]) is a `ck_rt` leaf iff it has *no*
/// syscall-table entry; a non-intrinsic callee (a CkLang provider/user fn) is not
/// a leaf here (its body is walked on its own).
fn call_is_libc_leaf(
    body: &floor_ir::Body,
    callee: ExprId,
    dispatch: &OpDispatch,
    intrinsics: &IntrinsicTargets,
) -> bool {
    let fn_id = match body.expr(callee).kind {
        ExprKind::Ref(Resolution::Item(ItemRef::Fn(id))) => id,
        ExprKind::Ref(Resolution::Op(op)) => match dispatch.lookup(op) {
            Some(id) => id,
            None => return false,
        },
        _ => return false,
    };
    match intrinsics.lookup(fn_id) {
        // A registered intrinsic is a `ck_rt` (libc) leaf iff it is neither a
        // syscall leaf nor a machine-op leaf (FS4) — both of those are freestanding
        // (no external symbol beyond the imported `ck_syscall` trampoline).
        Some((module, op)) => {
            resolution::syscall_spec(module, op).is_none() && !resolution::is_machine_op(module, op)
        }
        None => false,
    }
}

/// Emit the freestanding object for a `-> Unit` `fn main`: the reachable user
/// functions (the dispatched CkLang providers, e.g. `StdoutLog::info`) via the
/// SHARED [`super::user_fn::emit_user_fns`], then a single exported `ck_entry`
/// whose body is the SHARED effect walk ([`super::emit_effect`]) over `body`,
/// returning `0`. It references no libc and no `ck_rt` symbol — only the imported
/// `ck_syscall` trampoline (emitted by the shared syscall-leaf path, resolved
/// from `ck_start.o`).
///
/// Scope is [`fn_main_is_freestanding`]: every reachable intrinsic leaf must be a
/// syscall leaf. A body reaching a `ck_rt` leaf never gets here (the driver routes
/// it to the libc + `ck_rt` link, `stdlib.md` §8 staging).
///
/// # Errors
/// [`CodegenError::Unsupported`] for a body form outside the shared effect frame;
/// [`CodegenError::StrLiteral`] for an unreadable `String` argument;
/// [`CodegenError::Backend`] if Cranelift fails to build the ISA or emit.
#[allow(clippy::too_many_arguments)] // FS4/R2d: the entry emit's inputs are irreducible — the body, its source, the four codegen maps, the turbofish widths, the match-arm tag map, and whether `main` returns an `Int` value.
pub fn emit_fn_main_object_freestanding(
    body: &floor_ir::Body,
    src: &str,
    intrinsics: &IntrinsicTargets,
    dispatch: &OpDispatch,
    user_fns: &[UserFn<'_>],
    asserts: AssertOps,
    variants: &VariantTags,
    mem_types: &MemTypes,
    match_arm_tags: &MatchArmTags,
    main_returns_int: bool,
) -> Result<Vec<u8>, CodegenError> {
    // Non-PIC (`is_pic = false`): the object is linked `-no-pie -static` into a
    // non-PIE static ELF, so non-PIC code keeps the entry a plain direct call.
    let isa = host_isa_with(false)?;
    let pointer = isa.pointer_type();
    let object_builder = ObjectBuilder::new(isa, "ck_program", default_libcall_names())
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    let mut module = ObjectModule::new(object_builder);

    // The dispatched CkLang provider fns (and their transitive callees) — emitted
    // by the SAME user-fn emitter the libc path uses. Empty for FS1/FS2.
    let user_ids = super::user_fn::emit_user_fns(
        &mut module,
        pointer,
        user_fns,
        (
            intrinsics,
            dispatch,
            asserts,
            variants,
            mem_types,
            match_arm_tags,
        ),
        &HashMap::new(),
    )?;

    let mut sig = module.make_signature();
    sig.returns.push(AbiParam::new(types::I64));
    let entry_id = module
        .declare_function(FREESTANDING_ENTRY_SYMBOL, Linkage::Export, &sig)
        .map_err(|e| CodegenError::Backend(e.to_string()))?;

    let empty_mock = MockStateCx::default();
    let inputs = UnitMainBody {
        body,
        src,
        intrinsics,
        dispatch,
        user_fns: &user_ids,
        asserts,
        variants,
        mem_types,
        match_arm_tags,
        pointer,
        mock: &empty_mock,
    };
    define_entry_fn(&mut module, entry_id, sig, &inputs, main_returns_int)?;

    module
        .finish()
        .emit()
        .map_err(|e| CodegenError::Backend(e.to_string()))
}

/// Define the `ck_entry` function: create its entry block and emit its terminator
/// ([`emit_entry_return`]) over `inputs` — `fn main` takes no parameters, so its
/// local slot map starts empty (`let` bindings populate it, R2a). Split out of
/// [`emit_fn_main_object_freestanding`] so that function stays under the R4
/// per-function line cap.
fn define_entry_fn(
    module: &mut ObjectModule,
    entry_id: cranelift_module::FuncId,
    sig: cranelift_codegen::ir::Signature,
    inputs: &UnitMainBody<'_>,
    main_returns_int: bool,
) -> Result<(), CodegenError> {
    let mut ctx = module.make_context();
    ctx.func.signature = sig;
    let mut fb_ctx = FunctionBuilderContext::new();
    {
        let mut fb = FunctionBuilder::new(&mut ctx.func, &mut fb_ctx);
        let block = fb.create_block();
        fb.switch_to_block(block);
        fb.seal_block(block);
        let mut locals = LocalSlots::new();
        emit_entry_return(&mut fb, module, inputs, &mut locals, main_returns_int)?;
        fb.finalize();
    }
    module
        .define_function(entry_id, &mut ctx)
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    module.clear_context(&mut ctx);
    Ok(())
}

/// Emit the `ck_entry` body's terminator. A `-> Int` main (FS4) emits its body as
/// a value and returns it — the hand-asm `_start` forwards `ck_entry`'s return as
/// the `exit_group` status, so `exit code == the stored value` observes the Memory
/// round-trip (mirrors the libc `build_main -> Int` path). A `-> Unit` main runs
/// its body for effect and returns `0` (FS1 unchanged).
fn emit_entry_return(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &mut LocalSlots,
    main_returns_int: bool,
) -> Result<(), CodegenError> {
    let root = inputs.body.root();
    if main_returns_int {
        let value = super::emit_block_value(fb, module, inputs, locals, root)?;
        fb.ins().return_(&[value]);
    } else {
        super::emit_effect(fb, module, inputs, locals, root)?;
        let zero = fb.ins().iconst(types::I64, 0);
        fb.ins().return_(&[zero]);
    }
    Ok(())
}
