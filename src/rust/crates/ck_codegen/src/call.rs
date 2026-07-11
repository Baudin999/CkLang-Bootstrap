//! Intrinsic call-site lowering — the shared floor leaf emit, split out of the
//! codegen root to keep it under the file-LoC cap (R3).
//!
//! [`emit_intrinsic_call`] is the ONE site every non-user call bottoms out in. It
//! maps the callee's registered `(module, op)` name to one of THREE leaf kinds
//! (`docs/stdlib.md` §2), never string-matching the call site:
//!
//! - a **machine-op leaf** (`Memory::handle_at` / `load` / `store` /
//!   `size_of<T>`, FS4) — a single Cranelift IR op (`iadd` / `load` / `store` /
//!   `iconst`), no external symbol at all;
//! - a **syscall leaf** (`Sys::write`, `Memory::os_acquire`/`os_release`) — the
//!   per-OS syscall number + marshalling ([`resolution::syscall_spec`]), lowered
//!   to `call ck_syscall(nr, a1..)` against the hand-asm trampoline;
//!   floor.
//!
//! Effect-position calls go through [`emit_intrinsic_call`] (any value is
//! discarded); value-position calls (`load<T>`, `os_acquire`, a value-returning
//! user fn) go through [`emit_call_value`]. Both share these leaf emits, so a leaf
//! lowers identically whether reached from `ck_entry`, a user fn, or an actor.

use cranelift_codegen::ir::{AbiParam, InstBuilder, MemFlags, Value, types};
use cranelift_frontend::FunctionBuilder;
use cranelift_module::{Linkage, Module};
use cranelift_object::ObjectModule;

use ck_hir::ItemRef;

use ck_lower::floor_ir::{ExprId, ExprKind, Resolution};

use super::resolution::{self, Marshal};
use super::value::emit_scalar_value;
use super::{CodegenError, LocalSlots, UnitMainBody, emit_arg, user_fn, user_fn_callee};

/// The hand-asm syscall trampoline (`crt/ck_start.s`), imported and resolved
/// against `ck_start.o` at link time. `i64 ck_syscall(i64 nr, i64 a1..a6)` — the
/// `SysV` `call` codegen emits; the trampoline shifts the args into the kernel's
/// syscall registers and executes the sole `syscall` instruction (`docs/stdlib.md`
/// §6.1). Every **syscall leaf** (`Sys::write`, `mmap`, `munmap`) lowers to a
/// `call` on this, whether reached from `ck_entry`, a user fn, or an actor.
const SYSCALL_SYMBOL: &str = "ck_syscall";

/// The trampoline's fixed parameter count: `ck_syscall(nr, a1..a6)` — the syscall
/// number plus the kernel's six argument slots (`crt/ck_start.s`). Cranelift
/// requires one consistent signature per imported symbol, so EVERY syscall leaf
/// declares + calls `ck_syscall` with exactly this arity, zero-padding the
/// argument slots the op does not use (`write` uses three, `mmap` all six). The
/// kernel ignores register/stack slots above a syscall's own arity, so padding is
/// safe; the trampoline always loads the 7th param (`a6`) off the stack.
const SYSCALL_PARAMS: usize = 7;

/// The Linux x86-64 `mmap` argument constants injected around `os_acquire(bytes)`
/// (the anonymous private read-write shape, `docs/stdlib.md` §3). These are per-OS-table
/// ABI facts, not `.ck` source: `addr = 0` (let the kernel choose), `prot =
/// PROT_READ | PROT_WRITE`, `flags = MAP_PRIVATE | MAP_ANONYMOUS`, `fd = -1`,
/// `offset = 0`.
const MMAP_ADDR: i64 = 0;
const MMAP_PROT_RW: i64 = 3;
const MMAP_FLAGS_PRIVATE_ANON: i64 = 0x22;
const MMAP_FD: i64 = -1;
const MMAP_OFFSET: i64 = 0;

/// Lower a call to a floor-intrinsic fn **for its effect** (any value discarded).
/// The callee's `FnId` — a concrete `Item(Fn)` or a dispatched interface `Op` —
/// maps to its `(module, op)` name, which selects the leaf kind: a machine-op
/// (`Memory::store` etc.) or a syscall (`Sys::write`, `os_release`). The call's
/// intrinsic-ness comes entirely from the callee's registered identity — never
/// from the call site. (The pre-FS8 external-symbol tier — `ck_rt_*` — is gone.)
pub(super) fn emit_intrinsic_call(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    callee: ExprId,
    args: &[ExprId],
) -> Result<(), CodegenError> {
    let (module_name, op, callee_span) = intrinsic_name(inputs, callee)?;

    // A machine-op leaf (FS4): `Memory::store` emits a `store` (Unit, no value);
    // `handle_at`/`load`/`size_of` would produce a value that is discarded here.
    if resolution::is_machine_op(module_name, op) {
        emit_machine_op(
            fb,
            module,
            inputs,
            locals,
            (module_name, op, callee_span),
            args,
        )?;
        return Ok(());
    }

    // A syscall leaf (`Sys::write`, `Memory::os_release`, `os_acquire`): marshal
    // its args and call the hand-asm `ck_syscall` trampoline; its `i64` result (a
    // byte count / address / `-errno`) is discarded in effect position.
    if let Some(spec) = resolution::syscall_spec(module_name, op) {
        emit_syscall_leaf(fb, module, inputs, locals, spec, args)?;
        return Ok(());
    }

    // Every registered intrinsic is a machine-op, a syscall, or a
    // pass-desugared special form (which never reaches codegen). Since FS8
    // there is no external-symbol tier left — an `= intrinsic` fn that is
    // none of the above has no lowering target, honestly.
    Err(CodegenError::Unsupported(callee_span))
}

/// Lower a call **for its value** — the value-position twin of
/// [`emit_intrinsic_call`]. A value-returning **user fn** (FS4's `roundtrip`)
/// folds to its emitted Cranelift function; a **machine-op leaf** that yields a
/// value (`handle_at` → `iadd`, `load` → `load`, `size_of` → `iconst`) or a
/// **syscall leaf** value (`os_acquire` → `mmap`'s returned address) emits the op
/// and returns its result. `store` / `os_release` are Unit and
/// are not value calls (an `Unsupported`).
pub(super) fn emit_call_value(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    call_id: ExprId,
) -> Result<Value, CodegenError> {
    let node = inputs.body.expr(call_id);
    let ExprKind::Call { callee, args } = &node.kind else {
        return Err(CodegenError::Unsupported(node.span));
    };
    // A value-returning user fn (its return value is the call's value).
    if let Some(fn_id) = user_fn_callee(inputs, *callee)
        && inputs.user_fns.contains_key(&fn_id)
    {
        return user_fn::emit_user_call_value(fb, module, inputs, locals, fn_id, args);
    }
    let (module_name, op, callee_span) = intrinsic_name(inputs, *callee)?;
    if resolution::is_machine_op(module_name, op) {
        return emit_machine_op(
            fb,
            module,
            inputs,
            locals,
            (module_name, op, callee_span),
            args,
        )?
        .ok_or(CodegenError::Unsupported(callee_span));
    }
    if let Some(spec) = resolution::syscall_spec(module_name, op) {
        return emit_syscall_leaf(fb, module, inputs, locals, spec, args);
    }
    Err(CodegenError::Unsupported(callee_span))
}

/// The `(module, op)` registered name of an intrinsic call's callee, plus the
/// callee's source span (the key into [`super::MemTypes`] and the error span). The
/// callee resolves to a `FnId` two ways — a concrete `Item(Fn)`, or a dispatched
/// interface `Op` — converging on the driver-built `IntrinsicTargets` map.
fn intrinsic_name<'a>(
    inputs: &'a UnitMainBody<'_>,
    callee: ExprId,
) -> Result<(&'a str, &'a str, ck_span::Span), CodegenError> {
    let callee_node = inputs.body.expr(callee);
    let fn_id = match callee_node.kind {
        ExprKind::Ref(Resolution::Item(ItemRef::Fn(fn_id))) => fn_id,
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
    Ok((module_name, op, callee_node.span))
}

/// Emit a **machine-op leaf** (FS4) as a single Cranelift IR op. `handle_at(base,
/// off)` → `iadd` (the one place pointer arithmetic exists); `load(at)` → a
/// `load` of `T`'s Cranelift type (from the driver's turbofish map, keyed by the
/// callee span); `store(at, v)` → a `store` of `v`'s word (Unit — returns `None`);
/// `size_of<T>()` → a compile-time `iconst` of `T`'s byte width. Operands are
/// emitted through the shared scalar value frame ([`emit_scalar_value`]), so a
/// nested `handle_at` inside a `load`/`store` recomputes the SAME address.
fn emit_machine_op(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    name: (&str, &str, ck_span::Span),
    args: &[ExprId],
) -> Result<Option<Value>, CodegenError> {
    let (_module_name, op, callee_span) = name;
    // Stage A: the format-driven scalar-ISA strategy, selected from the source
    // opcode (`Floor.iadd`'s body is `intrinsic.iadd`, `Floor.ieq`'s is
    // `intrinsic.icmp_eq`). The memory `load`/`store`/`handle_at`/`size_of` and
    // String ABI-word tiers stay below (they key off the fn NAME for the
    // coexisting Memory/Bytes bare-body compounds, and `load`/`store` share the
    // opcode name).
    if let Some(fmt) = super::format::classify(op) {
        return super::format::emit(fb, module, inputs, locals, &fmt, (op, callee_span), args)
            .map(Some);
    }
    match op {
        "handle_at" => {
            let [base, offset] = args else {
                return Err(CodegenError::Unsupported(callee_span));
            };
            let base = emit_scalar_value(fb, module, inputs, locals, *base)?;
            let off = emit_scalar_value(fb, module, inputs, locals, *offset)?;
            Ok(Some(fb.ins().iadd(base, off)))
        }
        "load" => {
            let [at] = args else {
                return Err(CodegenError::Unsupported(callee_span));
            };
            let addr = emit_scalar_value(fb, module, inputs, locals, *at)?;
            // B2b: a **type-accurate** typed load at `T`'s genuine machine width
            // — `load::<u8>` reads exactly one byte into a genuine `I8`,
            // `load::<u16>` two into an `I16`, `load::<Int>` an `i64` word. The
            // width is `T`'s scalar repr from the shared frame law
            // ([`mem_scalar_type`] → `ValueRepr` → `clif_type`); no per-width
            // special case, no i64-staging (`uload8`) that widened the byte.
            let ty = mem_scalar_type(inputs, callee_span)?;
            Ok(Some(fb.ins().load(ty, MemFlags::new(), addr, 0)))
        }
        "store" => {
            let [at, value] = args else {
                return Err(CodegenError::Unsupported(callee_span));
            };
            let addr = emit_scalar_value(fb, module, inputs, locals, *at)?;
            let val = emit_scalar_value(fb, module, inputs, locals, *value)?;
            // B2b: a **type-accurate** typed store — the operand arrives at `T`'s
            // genuine machine width (a `42::<u8>` is a real `I8`, B2b (a)), so a
            // plain `store` writes exactly `T`'s bytes (one for `u8`, two for
            // `u16`, eight for `Int`). No `istore8` truncating an i64 stand-in.
            fb.ins().store(MemFlags::new(), val, addr, 0);
            Ok(None)
        }
        // MA1.5: the String ABI-word selection tier (`str_abi_word`).
        "of_str" | "str_len" => str_abi_word(fb, module, inputs, locals, (op, callee_span), args),
        "size_of" => {
            let kind = inputs
                .mem_types
                .lookup(callee_span)
                .ok_or(CodegenError::Unsupported(callee_span))?;
            // The byte width comes from the shared frame law (`ck_lower::layout`).
            let width = kind.field_repr().byte_width();
            Ok(Some(fb.ins().iconst(types::I64, i64::from(width))))
        }
        _ => Err(CodegenError::Unsupported(callee_span)),
    }
}

/// The String ABI-word selection tier (MA1.5) — no instruction at all: the
/// String argument arrives as its `(ptr, len)` words and `Bytes::of_str` IS
/// word 0 (the content base), `Bytes::str_len` word 1 (the byte length).
fn str_abi_word(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    name: (&str, ck_span::Span),
    args: &[ExprId],
) -> Result<Option<Value>, CodegenError> {
    let (op, callee_span) = name;
    let [s] = args else {
        return Err(CodegenError::Unsupported(callee_span));
    };
    let mut words = Vec::new();
    emit_arg(fb, module, inputs, locals, *s, &mut words)?;
    let [ptr, len] = words.as_slice() else {
        return Err(CodegenError::Unsupported(callee_span));
    };
    Ok(Some(if op == "of_str" { *ptr } else { *len }))
}

/// The Cranelift value type a `Memory::load<T>` reads — `T`'s scalar repr from the
/// driver's turbofish map (keyed by the callee span). A scalar `T` (`Int` /
/// variant) is one word; a `String` `T` (two words) is outside this slice's
/// single-value load frame.
fn mem_scalar_type(
    inputs: &UnitMainBody<'_>,
    callee_span: ck_span::Span,
) -> Result<cranelift_codegen::ir::Type, CodegenError> {
    let kind = inputs
        .mem_types
        .lookup(callee_span)
        .ok_or(CodegenError::Unsupported(callee_span))?;
    match super::value::repr_types(kind.field_repr(), inputs.pointer).as_slice() {
        [ty] => Ok(*ty),
        _ => Err(CodegenError::Unsupported(callee_span)),
    }
}

/// Emit a **syscall leaf** as `call ck_syscall(nr, a1..)` to the hand-asm
/// trampoline, returning its `i64` result (a byte count, an mmap address, or
/// `-errno`). Marshalling is per-op ([`Marshal`]): `PassThrough` maps the args
/// 1:1 through the shared [`emit_arg`] frame (so `Sys::write`'s `String` buf
/// expands to `(ptr, len)`, and `os_release`'s `region`/`bytes` pass verbatim);
/// `MmapAnon` injects the fixed Linux `mmap` constants around the single `bytes`
/// argument (a 6-arg syscall — its 7th `ck_syscall` param `offset` rides the
/// stack, handled by the trampoline).
///
/// **Errno (`docs/stdlib.md` §6.3):** the raw `i64` is returned as-is. An `mmap`
/// failure yields `-errno` (in `-4095..-1`), an invalid address; the rich OOM
/// upcall (`Panic::raise` / R11) is not built freestanding yet — it is an
/// explicitly-deferred FS9 gap, not faked here.
fn emit_syscall_leaf(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    spec: resolution::SyscallSpec,
    args: &[ExprId],
) -> Result<Value, CodegenError> {
    let mut marshalled: Vec<Value> = vec![fb.ins().iconst(types::I64, spec.nr)];
    match spec.marshal {
        Marshal::PassThrough => {
            for &arg in args {
                emit_arg(fb, module, inputs, locals, arg, &mut marshalled)?;
            }
        }
        Marshal::MmapAnon => {
            let [bytes] = args else {
                return Err(CodegenError::Unsupported(inputs.body.expr(args[0]).span));
            };
            let len = emit_scalar_value(fb, module, inputs, locals, *bytes)?;
            marshalled.push(fb.ins().iconst(types::I64, MMAP_ADDR));
            marshalled.push(len);
            marshalled.push(fb.ins().iconst(types::I64, MMAP_PROT_RW));
            marshalled.push(fb.ins().iconst(types::I64, MMAP_FLAGS_PRIVATE_ANON));
            marshalled.push(fb.ins().iconst(types::I64, MMAP_FD));
            marshalled.push(fb.ins().iconst(types::I64, MMAP_OFFSET));
        }
        Marshal::OpenAt => {
            let [dirfd, path, flags, mode] = args else {
                return Err(CodegenError::Unsupported(inputs.body.expr(args[0]).span));
            };
            // The path `String` marshals to its base pointer only: the kernel
            // reads a NUL-terminated C string (the trailing NUL is in the source
            // literal), so its `len` word is dropped.
            let mut path_words = Vec::new();
            emit_arg(fb, module, inputs, locals, *path, &mut path_words)?;
            let [path_ptr, _path_len] = path_words.as_slice() else {
                return Err(CodegenError::Unsupported(inputs.body.expr(*path).span));
            };
            marshalled.push(emit_scalar_value(fb, module, inputs, locals, *dirfd)?);
            marshalled.push(*path_ptr);
            marshalled.push(emit_scalar_value(fb, module, inputs, locals, *flags)?);
            marshalled.push(emit_scalar_value(fb, module, inputs, locals, *mode)?);
        }
    }
    // Zero-pad the unused argument slots to the trampoline's fixed arity, so every
    // `ck_syscall` call declares the same signature (Cranelift requires it).
    while marshalled.len() < SYSCALL_PARAMS {
        marshalled.push(fb.ins().iconst(types::I64, 0));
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
    let call = fb.ins().call(func_ref, &marshalled);
    Ok(fb.inst_results(call)[0])
}
