//! LC10's codegen half: the **raise cell** data object and the entry-boundary
//! **crash sink**.
//!
//! The pass owns the whole raise/`defer`/`trap` desugaring
//! (`ck_lower::lower::raise_lower` — the error-return transform over
//! [`ck_lower::raise_cell`]); codegen contributes exactly two mechanical
//! pieces:
//!
//! 1. [`raise_cell_addr`] — materialize the cell's address
//!    ([`floor_ir::ExprKind::RaiseSlot`]); the writable zero-initialized data
//!    object is defined on first touch, so a program that never raises never
//!    carries one (bit-for-bit unchanged binaries).
//! 2. [`emit_crash_check`] — the boundary check an entry wrapper's `Return`
//!    runs when the program may raise: a pending tag means the raise
//!    propagated past every `trap`, and per the §0 lock that is a **crash to
//!    be observed**, not swallowed — the freestanding `fn main` writes
//!    `<error>: <hint>` to stderr and exits [`CRASH_EXIT`]; the libc-floor
//!    `fn main` and the actor behavior report through the `ck_rt` upcalls
//!    (`ck_rt_main_crash` / `ck_rt_actor_crash`), which put an
//!    `ActorCrashed` event on the meta stream (and, for the actor, flip the
//!    despawn to `Crashed`).

use cranelift_codegen::ir::{AbiParam, InstBuilder, MemFlags, Type, Value, types};
use cranelift_frontend::FunctionBuilder;
use cranelift_module::{FuncId, FuncOrDataId, Linkage, Module};
use cranelift_object::ObjectModule;

use ck_lower::floor_ir::{self, ExprKind};
use ck_lower::raise_cell;

use super::CodegenError;

/// The crash exit code an unhandled raise terminates the process with —
/// distinct from every small `-> Int` result the corpus proves (and from 0).
pub const CRASH_EXIT: i64 = 101;

/// The `ck_rt` upcall the libc-floor `fn main` boundary reports through.
const MAIN_CRASH_SYMBOL: &str = "ck_rt_main_crash";
/// The `ck_rt` upcall the actor-behavior boundary reports through.
const ACTOR_CRASH_SYMBOL: &str = "ck_rt_actor_crash";
/// The freestanding trampoline (`crt/ck_start.s`) — the stderr-write leaf.
const SYSCALL_SYMBOL: &str = "ck_syscall";
/// `ck_syscall`'s fixed arity: the number + six argument slots.
const SYSCALL_PARAMS: usize = 7;
/// Linux x86-64 `write`.
const SYS_WRITE: i64 = 1;
/// The stderr file descriptor.
const STDERR: i64 = 2;

/// Where an entry wrapper's `Return` reports an unhandled pending raise.
/// `None` (every user fn, and every program that cannot raise) emits nothing —
/// the return stays byte-identical to pre-LC10.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum CrashSink {
    /// No boundary check (a user fn, or a program with no raise).
    None,
    /// The freestanding `fn main`: write `<error>: <hint>\n` to stderr via
    /// `ck_syscall`, return [`CRASH_EXIT`] as the entry's result word.
    FreestandingMain,
    /// The libc-floor `fn main`: `ck_rt_main_crash(err, hint, span)` emits the
    /// meta event and returns the process exit code.
    LibcMain,
    /// The actor behavior: `ck_rt_actor_crash(err, hint, span)` records the
    /// crash for `ck_rt_run_actor` (despawn flips to `Crashed`, exit nonzero).
    ActorBehavior,
}

/// Whether any lowered body touches the raise cell — the trigger for both the
/// cell's definition and the entry wrapper's boundary check.
pub(crate) fn body_uses_raise(body: &floor_ir::Body) -> bool {
    body.iter().any(|e| matches!(e.kind, ExprKind::RaiseSlot))
}

/// The entry wrapper's crash sink: `sink` when the program (the entry body or
/// any reachable user fn) touches the raise cell, [`CrashSink::None`]
/// otherwise — a raise-free program keeps byte-identical returns.
pub(crate) fn program_sink(
    sink: CrashSink,
    body: &floor_ir::Body,
    user_fns: &[super::UserFn<'_>],
) -> CrashSink {
    if body_uses_raise(body) || user_fns.iter().any(|uf| body_uses_raise(uf.body)) {
        sink
    } else {
        CrashSink::None
    }
}

/// The raise cell's address (one pointer word). Declares the writable,
/// zero-initialized `Linkage::Local` data object on first touch and reuses it
/// after — one cell per program, [`ck_lower::raise_cell::SIZE`] bytes.
pub(crate) fn raise_cell_addr(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    pointer: Type,
) -> Result<Value, CodegenError> {
    let existing = match module.declarations().get_name(raise_cell::SYMBOL) {
        Some(FuncOrDataId::Data(id)) => Some(id),
        Some(FuncOrDataId::Func(_)) => {
            return Err(CodegenError::Backend(
                "raise-cell symbol collides with a function".to_owned(),
            ));
        }
        None => None,
    };
    let data_id = if let Some(id) = existing {
        id
    } else {
        let id = module
            .declare_data(raise_cell::SYMBOL, Linkage::Local, true, false)
            .map_err(|e| CodegenError::Backend(e.to_string()))?;
        let mut data = cranelift_module::DataDescription::new();
        data.define_zeroinit(raise_cell::SIZE as usize);
        module
            .define_data(id, &data)
            .map_err(|e| CodegenError::Backend(e.to_string()))?;
        id
    };
    let gv = module.declare_data_in_func(data_id, fb.func);
    Ok(fb.ins().symbol_value(pointer, gv))
}

/// Emit the boundary check ahead of an entry wrapper's normal return: load
/// the cell's tag; pending → the sink's crash block (report + nonzero /
/// recorded exit), clear → fall through into the normal return emission (the
/// builder is left positioned in the fall-through block).
pub(crate) fn emit_crash_check(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    pointer: Type,
    sink: CrashSink,
) -> Result<(), CodegenError> {
    if sink == CrashSink::None {
        return Ok(());
    }
    let addr = raise_cell_addr(fb, module, pointer)?;
    let tag = fb.ins().load(
        types::I64,
        MemFlags::trusted(),
        addr,
        word_off(raise_cell::TAG),
    );
    let crash = fb.create_block();
    let cont = fb.create_block();
    fb.ins().brif(tag, crash, &[], cont, &[]);
    fb.switch_to_block(crash);
    emit_crash_report(fb, module, pointer, addr, sink)?;
    fb.switch_to_block(cont);
    Ok(())
}

/// The cell's report words: `(name_ptr, name_len, hint_ptr, hint_len,
/// span_file, span_start, span_end)`.
fn load_report_words(fb: &mut FunctionBuilder, addr: Value) -> [Value; 7] {
    let word = |fb: &mut FunctionBuilder, off: u32| {
        fb.ins()
            .load(types::I64, MemFlags::trusted(), addr, word_off(off))
    };
    [
        word(fb, raise_cell::NAME_PTR),
        word(fb, raise_cell::NAME_LEN),
        word(fb, raise_cell::HINT_PTR),
        word(fb, raise_cell::HINT_LEN),
        word(fb, raise_cell::SPAN_FILE),
        word(fb, raise_cell::SPAN_START),
        word(fb, raise_cell::SPAN_END),
    ]
}

fn word_off(off: u32) -> i32 {
    i32::try_from(off).unwrap_or(0)
}

/// Fill the crash block per sink; each variant ends the block with a return.
fn emit_crash_report(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    pointer: Type,
    addr: Value,
    sink: CrashSink,
) -> Result<(), CodegenError> {
    let report = load_report_words(fb, addr);
    match sink {
        CrashSink::None => Ok(()),
        CrashSink::FreestandingMain => {
            // `<error>: <hint>\n` to stderr, then the crash exit word. The
            // meta stream is a ck_rt (pre-FS6) surface — freestanding output
            // is the honest stderr interim, reported in lowering.md's LC10 row.
            let [name_ptr, name_len, hint_ptr, hint_len, _, _, _] = report;
            emit_stderr_write(fb, module, name_ptr, name_len)?;
            let (sep_ptr, sep_len) = super::strings::emit_bytes(fb, module, b": ", pointer)?;
            emit_stderr_write(fb, module, sep_ptr, sep_len)?;
            emit_stderr_write(fb, module, hint_ptr, hint_len)?;
            let (nl_ptr, nl_len) = super::strings::emit_bytes(fb, module, b"\n", pointer)?;
            emit_stderr_write(fb, module, nl_ptr, nl_len)?;
            let code = fb.ins().iconst(types::I64, CRASH_EXIT);
            fb.ins().return_(&[code]);
            Ok(())
        }
        CrashSink::LibcMain => {
            let func = declare_crash_upcall(module, MAIN_CRASH_SYMBOL, true)?;
            let func_ref = module.declare_func_in_func(func, fb.func);
            let call = fb.ins().call(func_ref, &report);
            let code = fb.inst_results(call)[0];
            fb.ins().return_(&[code]);
            Ok(())
        }
        CrashSink::ActorBehavior => {
            let func = declare_crash_upcall(module, ACTOR_CRASH_SYMBOL, false)?;
            let func_ref = module.declare_func_in_func(func, fb.func);
            fb.ins().call(func_ref, &report);
            fb.ins().return_(&[]);
            Ok(())
        }
    }
}

/// Declare a `ck_rt` crash upcall: seven `i64` report words in, an `i32`
/// exit code out when `returns_code`.
fn declare_crash_upcall(
    module: &mut ObjectModule,
    symbol: &str,
    returns_code: bool,
) -> Result<FuncId, CodegenError> {
    let mut sig = module.make_signature();
    for _ in 0..7 {
        sig.params.push(AbiParam::new(types::I64));
    }
    if returns_code {
        sig.returns.push(AbiParam::new(types::I32));
    }
    module
        .declare_function(symbol, Linkage::Import, &sig)
        .map_err(|e| CodegenError::Backend(e.to_string()))
}

/// `ck_syscall(write, stderr, ptr, len, 0, 0, 0)` — the same fixed-arity
/// trampoline signature every syscall leaf declares (`call.rs`).
fn emit_stderr_write(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    ptr: Value,
    len: Value,
) -> Result<(), CodegenError> {
    let mut args = vec![
        fb.ins().iconst(types::I64, SYS_WRITE),
        fb.ins().iconst(types::I64, STDERR),
        ptr,
        len,
    ];
    while args.len() < SYSCALL_PARAMS {
        args.push(fb.ins().iconst(types::I64, 0));
    }
    let mut sig = module.make_signature();
    for &value in &args {
        sig.params
            .push(AbiParam::new(fb.func.dfg.value_type(value)));
    }
    sig.returns.push(AbiParam::new(types::I64));
    let func_id = module
        .declare_function(SYSCALL_SYMBOL, Linkage::Import, &sig)
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    let func_ref = module.declare_func_in_func(func_id, fb.func);
    fb.ins().call(func_ref, &args);
    Ok(())
}
