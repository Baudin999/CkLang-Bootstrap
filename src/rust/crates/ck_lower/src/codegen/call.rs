//! Intrinsic call-site lowering — the shared floor/syscall leaf emit, split out
//! of the codegen root to keep it under the file-LoC cap (R3).
//!
//! [`emit_intrinsic_call`] is the ONE site every non-user call bottoms out in: a
//! concrete provider call, an interface op the driver dispatched to a provider
//! intrinsic, and — the FS3 addition — a **syscall leaf** (`Sys::write`). It maps
//! the callee's registered `(module, op)` name to either a `ck_rt` symbol
//! (`resolution::intrinsic_target`) or a per-OS syscall number
//! (`resolution::syscall_spec`); the syscall branch emits `call ck_syscall(nr,
//! a1..)` to the hand-asm trampoline. This is the shared-emit refactor's point:
//! one code path serves a syscall leaf whether reached from `ck_entry`, a user fn
//! (a CkLang provider like `StdoutLog::info`), or an actor.

use cranelift_codegen::ir::{AbiParam, InstBuilder, Value, types};
use cranelift_frontend::FunctionBuilder;
use cranelift_module::{Linkage, Module};
use cranelift_object::ObjectModule;

use ck_hir::ItemRef;

use crate::floor_ir::{ExprId, ExprKind, Resolution};

use super::{CodegenError, LocalSlots, UnitMainBody, emit_arg, resolution};

/// The hand-asm syscall trampoline (`crt/ck_start.s`), imported and resolved
/// against `ck_start.o` at link time. `i64 ck_syscall(i64 nr, i64 a1..a6)` — the
/// `SysV` `call` codegen emits; the trampoline shifts the args into the kernel's
/// syscall registers and executes the sole `syscall` instruction (`stdlib.md`
/// §6.1). Every **syscall leaf** (`Sys::write`, …) lowers to a `call` on this,
/// whether reached from `ck_entry`, a user fn, or an actor — one shared path.
const SYSCALL_SYMBOL: &str = "ck_syscall";

/// Lower a call to a floor-intrinsic fn: resolve the callee to a concrete
/// intrinsic `FnId`, map its `(module, op)` to a floor symbol, lower the
/// arguments to a flat value list, import the floor symbol with a signature read
/// off those argument values, and emit the call. The call's intrinsic-ness comes
/// entirely from the callee's registered identity — never from the call site.
///
/// The callee is resolved to its `FnId` two ways, converging on the same target
/// map: a **concrete** provider call ([`Resolution::Item`]`(`[`ItemRef::Fn`]`)`,
/// e.g. `StdoutLog::info`) names the `fn` directly; an **interface** call
/// ([`Resolution::Op`], e.g. `Log::info`) is folded through the driver's
/// compile-time `OpDispatch` to the provider `fn` the tree-search bound it to.
/// From the resolved `FnId` on, both forms share one path — and a **syscall
/// leaf** (`Sys::write`) short-circuits to [`emit_syscall_leaf`] before the
/// `ck_rt`-symbol map.
pub(super) fn emit_intrinsic_call(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    callee: ExprId,
    args: &[ExprId],
) -> Result<(), CodegenError> {
    let callee_node = inputs.body.expr(callee);
    let fn_id = match callee_node.kind {
        // Concrete provider call: the `fn` is named directly.
        ExprKind::Ref(Resolution::Item(ItemRef::Fn(fn_id))) => fn_id,
        // Interface call: the driver's compile-time dispatch picked the provider
        // `fn` for this op (sole impl). A missing entry means the driver did not
        // bind it (0 / 2+ providers) — that is a resolution error it already
        // raised, so reaching codegen unbound is a defensive `Unsupported`.
        ExprKind::Ref(Resolution::Op(op_id)) => inputs
            .dispatch
            .lookup(op_id)
            .ok_or(CodegenError::Unsupported(callee_node.span))?,
        _ => return Err(CodegenError::Unsupported(callee_node.span)),
    };
    let (module_name, op) = inputs
        .intrinsics
        .lookup(fn_id)
        .ok_or(CodegenError::Unsupported(callee_node.span))?;

    // A **syscall leaf** (`Sys::write`, …) is the other leaf kind (`stdlib.md`
    // §2/§3): it resolves to no linked `ck_rt` symbol — codegen marshals its args
    // and calls the hand-asm `ck_syscall` trampoline. Checked before the
    // `ck_rt`-symbol map so this one site serves a syscall leaf uniformly whether
    // reached from `ck_entry`, a user fn (a CkLang provider like `StdoutLog::info`),
    // or an actor. The leaf's identity + number come from the callee's registered
    // `(module, op)` name, never from string-matching the call site.
    if let Some(spec) = resolution::syscall_spec(module_name, op) {
        return emit_syscall_leaf(fb, module, inputs, locals, spec, args);
    }

    let symbol = resolution::intrinsic_target(module_name, op)
        .ok_or(CodegenError::Unsupported(callee_node.span))?;

    let mut arg_vals = Vec::new();
    for &arg in args {
        emit_arg(fb, module, inputs, locals, arg, &mut arg_vals)?;
    }
    let mut sig = module.make_signature();
    for &value in &arg_vals {
        sig.params
            .push(AbiParam::new(fb.func.dfg.value_type(value)));
    }
    let func_id = module
        .declare_function(symbol, Linkage::Import, &sig)
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    let func_ref = module.declare_func_in_func(func_id, fb.func);
    fb.ins().call(func_ref, &arg_vals);
    Ok(())
}

/// Emit a **syscall leaf** call as `call ck_syscall(nr, a1..)` to the hand-asm
/// trampoline (`crt/ck_start.s`, the sole `syscall` instruction). `spec` carries
/// the per-OS syscall number (`resolution::syscall_spec`, keyed by the callee's
/// registered `(module, op)` name); the arguments marshal through the *shared*
/// [`emit_arg`] frame — a literal, a param `Ref`, a projected field — so the
/// `msg` param of a CkLang provider (`Sys::write(1, msg)`) becomes its bound
/// `(ptr, len)` exactly as any other argument. `ck_syscall` is an *imported*
/// function resolved from `ck_start.o` at link time; its `i64` result (a byte
/// count or `-errno`) is discarded (`stdlib.md` §6.3, FS2/FS3 ignore it).
fn emit_syscall_leaf(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    spec: resolution::SyscallSpec,
    args: &[ExprId],
) -> Result<(), CodegenError> {
    // The trampoline's first C arg is the syscall number, then the op's args.
    let mut marshalled: Vec<Value> = vec![fb.ins().iconst(types::I64, spec.nr)];
    for &arg in args {
        emit_arg(fb, module, inputs, locals, arg, &mut marshalled)?;
    }
    let mut sig = module.make_signature();
    for &value in &marshalled {
        sig.params
            .push(AbiParam::new(fb.func.dfg.value_type(value)));
    }
    sig.returns.push(AbiParam::new(types::I64));
    let func_id = module
        .declare_function(SYSCALL_SYMBOL, Linkage::Import, &sig)
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    let func_ref = module.declare_func_in_func(func_id, fb.func);
    fb.ins().call(func_ref, &marshalled);
    Ok(())
}
