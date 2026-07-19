//! Intrinsic call-site lowering — the shared floor leaf emit, split out of the
//! codegen root to keep it under the file-LoC cap (R3).
//!
//! [`emit_intrinsic_call`] is the ONE site every non-user call bottoms out in.
//! It maps the callee's **body opcode** (`= intrinsic.<opcode>`, read off
//! `Floor.ck` by the driver — the fn name never decides) to one of two leaf
//! kinds (`docs/stdlib.md` §2), never string-matching the call site:
//!
//! - a **machine-op leaf** (the scalar ISA + `load`/`store`) — a single
//!   Cranelift IR op, emitted verbatim through the format strategy, no
//!   external symbol at all;
//! - a **syscall leaf** (`write`/`openat`/`mmap`/…) — the per-OS syscall
//!   number + marshalling ([`resolution::syscall_spec`]), lowered to
//!   `call ck_syscall(nr, a1..)` against the hand-asm trampoline.
//!
//! The condemned compounds (the `Memory` rump, the `Bytes` ABI-word pair) are
//! the fn-name-keyed residue, allow-listed until their owning slices land.
//!
//! Effect-position calls go through [`emit_intrinsic_call`] (any value is
//! discarded); value-position calls (`load<T>`, `os_acquire`, a value-returning
//! user fn) go through [`emit_call_value`]. Both share these leaf emits, so a leaf
//! lowers identically whether reached from `ck_entry`, a user fn, or an actor.

use cranelift_codegen::ir::{AbiParam, InstBuilder, MemFlags, Value, types};
use cranelift_frontend::FunctionBuilder;
use cranelift_module::{Linkage, Module};
use cranelift_object::ObjectModule;

use ck_hir::{FnId, ItemRef};

use ck_lower::floor_ir::{ExprId, ExprKind, Resolution};

use super::resolution::{self, Marshal};
use super::value::emit_scalar_value;
use super::{CodegenError, LocalSlots, UnitMainBody, emit_arg, user_fn, user_fn_callee};

/// The hand-asm syscall trampoline (`crt/ck_start.s`), imported and resolved
/// against `ck_start.o` at link time. `i64 ck_syscall(i64 nr, i64 a1..a6)` — the
/// `SysV` `call` codegen emits; the trampoline shifts the args into the kernel's
/// syscall registers and executes the sole `syscall` instruction (`docs/stdlib.md`
/// §6.1). Every **syscall leaf** (`Floor::write_bytes`, `mmap`, `munmap`) lowers to a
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
/// maps to its `(module, op)` pair (op = the body opcode, or the fn name for a
/// condemned bare-body compound), which selects the leaf kind: a machine-op
/// (`Floor::store` etc.) or a syscall (`Floor::write_bytes`, `os_release`). The
/// call's intrinsic-ness comes entirely from the callee's identity — never
/// from the call site. (The pre-FS8 external-symbol tier — `ck_rt_*` — is gone.)
pub(super) fn emit_intrinsic_call(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    callee: ExprId,
    args: &[ExprId],
) -> Result<(), CodegenError> {
    let (module_name, op, callee_span, fn_id) = intrinsic_name(inputs, callee)?;

    // A machine-op leaf (FS4): `Memory::store` emits a `store` (Unit, no value);
    // `handle_at`/`load` would produce a value that is discarded here.
    if resolution::is_machine_op(module_name, op) {
        emit_machine_op(
            fb,
            module,
            inputs,
            locals,
            (module_name, op, callee_span),
            (args, fn_id),
        )?;
        return Ok(());
    }

    // A syscall leaf (`Floor::write_bytes`, `Floor::munmap`, `Floor::mmap`): marshal
    // its args and call the hand-asm `ck_syscall` trampoline; its `i64` result (a
    // byte count / address / `-errno`) is discarded in effect position.
    if let Some(spec) = resolution::syscall_spec(op) {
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
/// value (`handle_at` → `iadd`, `load` → `load`) or a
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
        return user_fn::emit_user_call_value(fb, module, inputs, locals, fn_id, (call_id, args));
    }
    let (module_name, op, callee_span, fn_id) = intrinsic_name(inputs, *callee)?;
    if resolution::is_machine_op(module_name, op) {
        return emit_machine_op(
            fb,
            module,
            inputs,
            locals,
            (module_name, op, callee_span),
            (args, fn_id),
        )?
        .ok_or(CodegenError::Unsupported(callee_span));
    }
    if let Some(spec) = resolution::syscall_spec(op) {
        return emit_syscall_leaf(fb, module, inputs, locals, spec, args);
    }
    Err(CodegenError::Unsupported(callee_span))
}

/// Lower a call in **multi-word consumption position** — the words-list twin of
/// [`emit_call_value`], pushing the call's value word(s) onto `out`. A
/// value-returning **user fn** yields its result words verbatim: one for a
/// scalar, the `(ptr, len)` pair for a two-word `String` (`ValueRepr::Str`), the
/// flattened fields for a record — each selected by the return ABI's width,
/// never a type name (the concat `++` now lowers to a `Concat::concat` call whose
/// two-word String result a single `Value` cannot hold). A **leaf** call (a
/// machine-op / syscall) is always one word, taken through [`emit_call_value`].
pub(super) fn emit_call_words(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    call_id: ExprId,
    out: &mut Vec<Value>,
) -> Result<(), CodegenError> {
    let node = inputs.body.expr(call_id);
    let ExprKind::Call { callee, args } = &node.kind else {
        return Err(CodegenError::Unsupported(node.span));
    };
    if let Some(fn_id) = user_fn_callee(inputs, *callee)
        && let Some(&func_id) = inputs.user_fns.get(&fn_id)
    {
        // A too-wide by-value return crosses through a caller-allocated return
        // area passed as the hidden leading argument; the callee stores its
        // words there, and we read them back onto `out` (the words the caller
        // consumes). A register return yields its words as the call's results.
        let area = super::value::emit_return_area(
            fb,
            inputs.body,
            inputs.body.type_of(call_id),
            inputs.pointer,
        );
        let mut arg_vals = Vec::new();
        if let Some((base, _)) = &area {
            arg_vals.push(*base);
        }
        for &arg in args {
            user_fn::emit_call_arg(fb, module, inputs, locals, arg, &mut arg_vals)?;
        }
        let func_ref = module.declare_func_in_func(func_id, fb.func);
        let call = fb.ins().call(func_ref, &arg_vals);
        if let Some((base, words)) = area {
            for (off, wty) in words {
                out.push(fb.ins().load(wty, MemFlags::trusted(), base, off));
            }
        } else {
            out.extend(fb.inst_results(call).to_vec());
        }
        return Ok(());
    }
    let value = emit_call_value(fb, module, inputs, locals, call_id)?;
    out.push(value);
    Ok(())
}

/// The `(module, op)` registered name of an intrinsic call's callee, its resolved
/// [`FnId`] (the key into [`super::IntrinsicReshape`]), plus the callee's source
/// span (the key into [`super::MemTypes`] and the error span). The callee resolves
/// to a `FnId` two ways — a concrete `Item(Fn)`, or a dispatched interface `Op` —
/// converging on the driver-built `IntrinsicTargets` map.
fn intrinsic_name<'a>(
    inputs: &'a UnitMainBody<'_>,
    callee: ExprId,
) -> Result<(&'a str, &'a str, ck_span::Span, FnId), CodegenError> {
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
    Ok((module_name, op, callee_node.span, fn_id))
}

/// Emit a **machine-op leaf** as a single Cranelift IR op, keyed off the
/// **body opcode** (`Floor.ck`): a scalar-ISA opcode routes through the
/// format-driven strategy ([`super::format`] — `Floor::handle_at`'s body
/// `intrinsic.iadd` emits an `iadd` like any other Binary leaf); `load(at)` →
/// a `load` of `T`'s Cranelift type (from the driver's turbofish map, keyed by
/// the callee span); `store(at, v)` → a `store` of `v`'s word (Unit — returns
/// `None`). The one fn-name-keyed arm left is the condemned `Bytes` ABI-word
/// pair (bare `= intrinsic` — no opcode; owning slice: prelude/String).
/// Operands are emitted through the shared scalar value frame
/// ([`emit_scalar_value`]), so a nested `handle_at` inside a `load`/`store`
/// recomputes the SAME address.
fn emit_machine_op(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    name: (&str, &str, ck_span::Span),
    call: (&[ExprId], FnId),
) -> Result<Option<Value>, CodegenError> {
    let (_module_name, op, callee_span) = name;
    let (args, fn_id) = call;
    if let Some(fmt) = super::format::classify(op) {
        // The scalar-ISA leaf's operands materialize through the one generic value
        // law: a bare-param operand emits the call argument as-is; a `base.offset`
        // operand projects that field off its argument (the driver-settled reshape
        // plan). `load`/`store` below never reshape (their operands are always bare
        // params), so the plan rides only this arm.
        let reshape = inputs.reshape.lookup(fn_id).unwrap_or(&[]);
        return super::format::emit(
            fb,
            module,
            inputs,
            locals,
            &fmt,
            (op, callee_span),
            (args, reshape),
        )
        .map(Some);
    }
    match op {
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
        // MA1.5: the String ABI-word selection tier (`str_abi_word`) — the
        // condemned `Bytes` compound pair (owning slice: prelude/String).
        "of_str" | "str_len" | "as_str" => {
            str_abi_word(fb, module, inputs, locals, (op, callee_span), args)
        }
        _ => Err(CodegenError::Unsupported(callee_span)),
    }
}

/// The String ABI-word selection tier (MA1.5) — the condemned `Bytes` compound
/// family (owning slice: prelude/String). All three ops are pure word picking /
/// composition over the two-word `(ptr, len)` / `(offset, size)` value shapes,
/// never an instruction:
///
/// - `str_len(s)` IS word 1 of the String (the byte length), one word.
/// - `of_str(s)` builds an HONEST two-word `Region { offset: ptr, size: len }`
///   frame and returns its base pointer — the exact shape `Alloc::os_acquire`'s
///   Region return has — so a Region-typed syscall arg rebases to `.offset`
///   ([`emit_syscall_arg`]) and `Bytes::copy` flattens it (FC-a) by the one
///   generic value law.
/// - `as_str(r, len)` is the INVERSE (operators B2): it selects `r`'s pointer
///   word (`Region` word 0) and pairs it with the `len` argument into a two-word
///   `(ptr, len)` String frame, returned as its base pointer — the same shape a
///   String literal (`StrValue`) materializes. This is what lets `Concat` build
///   its result String in pure CkLang, retiring the Rust concat lowering.
fn str_abi_word(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    name: (&str, ck_span::Span),
    args: &[ExprId],
) -> Result<Option<Value>, CodegenError> {
    let (op, callee_span) = name;
    let word = inputs.pointer.bytes();
    // `as_str(r, len)`: compose `r`'s pointer word with `len` into a String pair.
    if op == "as_str" {
        let [region, len_arg] = args else {
            return Err(CodegenError::Unsupported(callee_span));
        };
        let mut region_words = Vec::new();
        // The region flattens by the generic FC-a boundary law: a `Region` LOCAL
        // is held as a frame base pointer (one word), so it must be flattened to
        // its `(offset, size)` pair here — `emit_call_arg` reads the layout and
        // loads both words, exactly as a user-fn call site does. A genuine
        // two-word value (a param) passes straight through.
        super::user_fn::emit_call_arg(fb, module, inputs, locals, *region, &mut region_words)?;
        let [ptr, _size] = region_words.as_slice() else {
            return Err(CodegenError::Unsupported(callee_span));
        };
        let ptr = *ptr;
        let len = emit_scalar_value(fb, module, inputs, locals, *len_arg)?;
        let base = super::value::emit_frame_addr(fb, inputs.pointer, 2 * word);
        fb.ins().store(MemFlags::trusted(), ptr, base, 0);
        fb.ins()
            .store(MemFlags::trusted(), len, base, word.cast_signed());
        return Ok(Some(base));
    }
    let [s] = args else {
        return Err(CodegenError::Unsupported(callee_span));
    };
    let mut words = Vec::new();
    // The String / Region operand flattens by the same generic law: a `String`
    // passes its `(ptr, len)` pair straight through (not a record layout), a
    // `Region` held as a base pointer flattens to its two words.
    super::user_fn::emit_call_arg(fb, module, inputs, locals, *s, &mut words)?;
    let [ptr, len] = words.as_slice() else {
        return Err(CodegenError::Unsupported(callee_span));
    };
    if op == "str_len" {
        return Ok(Some(*len));
    }
    // `of_str`: the two-word `Region` frame (`offset` at word 0, `size` at word 1),
    // returned as its base pointer — a genuine Region value like any record.
    let base = super::value::emit_frame_addr(fb, inputs.pointer, 2 * word);
    fb.ins().store(MemFlags::trusted(), *ptr, base, 0);
    fb.ins()
        .store(MemFlags::trusted(), *len, base, word.cast_signed());
    Ok(Some(base))
}

/// The single Cranelift value type a turbofished machine-op's pinned `T` reads as
/// — `T`'s general [`ValueRepr`](ck_lower::layout::ValueRepr) from the driver's
/// turbofish map (keyed by the callee span), reduced to its one word type via the
/// generic repr law. A single-word scalar `T` (`load::<u16>`'s `I16`,
/// `fcvt_from_sint::<f32,_>`'s `F32`) yields its type; a multi-word `T` (a
/// `String`, a record) is outside this single-value frame — `Unsupported`.
pub(super) fn mem_scalar_type(
    inputs: &UnitMainBody<'_>,
    callee_span: ck_span::Span,
) -> Result<cranelift_codegen::ir::Type, CodegenError> {
    let repr = inputs
        .mem_types
        .lookup(callee_span, inputs.active_fn)
        .ok_or(CodegenError::Unsupported(callee_span))?;
    match super::value::repr_types(repr, inputs.pointer).as_slice() {
        [ty] => Ok(*ty),
        _ => Err(CodegenError::Unsupported(callee_span)),
    }
}

/// Emit a **syscall leaf** as `call ck_syscall(nr, a1..)` to the hand-asm
/// trampoline, returning its `i64` result (a byte count, an mmap address, or
/// `-errno`). Marshalling is per-op ([`Marshal`]): `PassThrough` maps the args
/// 1:1 through the shared [`emit_arg`] frame (so `Floor::write_bytes`'s `String` buf
/// expands to `(ptr, len)`, and `os_release`'s `region`/`bytes` pass verbatim);
/// `MmapAnon` injects the fixed Linux `mmap` constants around the single `bytes`
/// argument (a 6-arg syscall — its 7th `ck_syscall` param `offset` rides the
/// stack, handled by the trampoline).
///
/// **Errno (`docs/stdlib.md` §6.3):** the raw `i64` is returned as-is. An `mmap`
/// failure yields `-errno` (in `-4095..-1`), an invalid address; the rich OOM
/// upcall (`Panic::raise` / R11) is not built freestanding yet — it is an
/// explicitly-deferred FS9 gap, not faked here.
/// Marshal one **pass-through** syscall argument, applying the documented generic
/// **rebase** (`Floor.ck` syscall header — "the leaf stays 1:1 in what it *emits*
/// and the rebase is generic"): a **Region-typed** pointer argument (`buf` /
/// `out` / `req`) passes its DATA ADDRESS — `region.offset`, the first flattened
/// word of the Region frame — never the frame pointer the kernel would then read
/// or clobber. Selection is on the arg's Region layout row ([`abi_layout_of`]),
/// never a name; every non-record scalar (`fd` / `len` / `clock_id`) goes through
/// the shared [`emit_arg`] unchanged.
fn emit_syscall_arg(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    arg: ExprId,
    out: &mut Vec<Value>,
) -> Result<(), CodegenError> {
    if let Some(ty) = inputs.body.type_of(arg)
        && super::value::abi_layout_of(ty, inputs.body.record_layouts()).is_some()
    {
        // The region's base address is its `offset` field = word 0 of the frame.
        let base = emit_scalar_value(fb, module, inputs, locals, arg)?;
        out.push(fb.ins().load(inputs.pointer, MemFlags::trusted(), base, 0));
        return Ok(());
    }
    emit_arg(fb, module, inputs, locals, arg, out)
}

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
                emit_syscall_arg(fb, module, inputs, locals, arg, &mut marshalled)?;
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
