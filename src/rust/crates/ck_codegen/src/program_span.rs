//! The bare-`fn main` **execution-span bracket** — the compiler's floor bracket
//! for the one run path that boots no actor (`plan.md` §4).
//!
//! A `fn main` has no `Supervisor`/actor to emit lifecycle events from in
//! CkLang, so `Meta.ck` never runs on that path and the run reporter has no
//! observed span. Instead the compiler brackets the synthesized `ck_entry`
//! wrapper (right beside the FS5 [`super::arena::emit_arena_install`] prologue)
//! with two `clock_gettime`s and writes ONE
//! [`ck_wire::MetaEvent::ProgramExecuted`] record just before the entry returns:
//!
//! 1. [`emit_prologue`] — `clock_gettime(CLOCK_REALTIME)` into a scratch
//!    `timespec`, compose `sec * 1e9 + nsec` (the exact shape `Time::now`
//!    uses), and stash the start ns in the scratch object.
//! 2. [`emit_epilogue`] — capture the end ns the same way, frame the
//!    length-prefixed `ProgramExecuted` record (bit-compatible with
//!    [`ck_wire::wire`]) into the scratch object, and `openat`/`write`/`close`
//!    it to the same `"meta.stream"` file `Meta.ck` appends to.
//!
//! Every syscall is an EXISTING freestanding leaf (`clock_gettime` 228, `openat`
//! 257, `write` 1, `close` 3 — no new ISA); the record is emitted as raw
//! Cranelift over a `Linkage::Local` BSS scratch object, so the `fn main` binary
//! links NO `Meta.ck`/`Time.ck` CkLang (the owner's bareness requirement). This
//! bracket runs ONLY on the bare-`fn main` entry — never an actor/test wrapper,
//! so `Meta.ck` stays the sole emitter of actor lifecycle events.

use cranelift_codegen::ir::{AbiParam, InstBuilder, MemFlags, Type, Value, types};
use cranelift_frontend::FunctionBuilder;
use cranelift_module::{DataDescription, FuncOrDataId, Linkage, Module};
use cranelift_object::ObjectModule;

use super::CodegenError;

/// The freestanding syscall trampoline (`crt/ck_start.s`).
const SYSCALL_SYMBOL: &str = "ck_syscall";
/// `ck_syscall`'s fixed arity: the number + six argument slots.
const SYSCALL_PARAMS: usize = 7;

// Linux x86-64 syscall numbers — the existing freestanding leaves (`Sys.ckh`).
const SYS_WRITE: i64 = 1;
const SYS_CLOSE: i64 = 3;
const SYS_CLOCK_GETTIME: i64 = 228;
const SYS_OPENAT: i64 = 257;

// `clock_gettime` / `openat` ABI constants — the same the `Time.ck` / `Meta.ck`
// floors inline (they are OS ABI facts, not module `const` refs).
const CLOCK_REALTIME: i64 = 0;
const AT_FDCWD: i64 = -100;
const OPEN_FLAGS: i64 = 1089; // O_WRONLY | O_CREAT | O_APPEND
const OPEN_MODE: i64 = 420; // 0644

/// The relative meta-stream path, NUL-terminated for the kernel — byte-identical
/// to `Meta.ck`'s `"meta.stream\0"`, resolved against the run's CWD (`AT_FDCWD`).
const META_PATH: &[u8] = b"meta.stream\0";

/// The `ProgramExecuted` wire discriminant (`ck_wire::wire`'s `TAG_PROGRAM_EXECUTED`).
const TAG_PROGRAM_EXECUTED: i64 = 11;
/// The record's body length: tag (1) + start (8) + end (8).
const BODY_LEN: i64 = 17;
/// The whole framed record: len prefix (4) + envelope timestamp (8) + body (17).
const RECORD_LEN: i64 = 29;

/// The scratch BSS object: a `timespec` staging area, the stashed start ns, and
/// the framed record buffer, all in one zero-initialized `Linkage::Local` data
/// object (like the arena / raise cells).
const SPAN_SYMBOL: &str = "ck_program_span";
const SPAN_SIZE: usize = 64;

// Byte offsets inside the scratch object.
const OFF_TIMESPEC: i32 = 0; // [0..16) tv_sec@0, tv_nsec@8 (reused per capture)
const OFF_START: i32 = 16; // [16..24) stashed start ns
const OFF_RECORD: i32 = 24; // [24..53) the 29-byte framed record
// Record field offsets, absolute within the scratch object.
const OFF_REC_LEN: i32 = OFF_RECORD; // [24..28) body_len u32
const OFF_REC_TS: i32 = OFF_RECORD + 4; // [28..36) envelope timestamp u64
const OFF_REC_TAG: i32 = OFF_RECORD + 12; // [36] tag u8
const OFF_REC_START: i32 = OFF_RECORD + 13; // [37..45) start u64
const OFF_REC_END: i32 = OFF_RECORD + 21; // [45..53) end u64

/// Emit the entry-wrapper PROLOGUE: capture the start ns and stash it. Runs once,
/// in the entry block, right where [`super::arena::emit_arena_install`] runs.
pub(crate) fn emit_prologue(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    pointer: Type,
) -> Result<(), CodegenError> {
    let scratch = span_scratch_addr(fb, module, pointer)?;
    let start = capture_now(fb, module, scratch)?;
    fb.ins()
        .store(MemFlags::trusted(), start, scratch, OFF_START);
    Ok(())
}

/// Emit the entry-wrapper EPILOGUE at a `Return`: capture the end ns, frame the
/// `ProgramExecuted` record, and write it to the meta stream — the best-effort
/// per-emit `openat`/`write`/`close` shape (a failed open makes the writes
/// harmless no-ops, exactly like `Meta.ck`).
pub(crate) fn emit_epilogue(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    pointer: Type,
) -> Result<(), CodegenError> {
    let scratch = span_scratch_addr(fb, module, pointer)?;
    let end = capture_now(fb, module, scratch)?;
    let start = fb
        .ins()
        .load(types::I64, MemFlags::trusted(), scratch, OFF_START);
    frame_record(fb, scratch, start, end);
    write_record(fb, module, pointer, scratch)?;
    Ok(())
}

/// `sec * 1e9 + nsec` from one `clock_gettime(CLOCK_REALTIME)` into the scratch
/// `timespec` — the exact composition `Time::now` uses, emitted directly.
fn capture_now(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    scratch: Value,
) -> Result<Value, CodegenError> {
    let clock_id = fb.ins().iconst(types::I64, CLOCK_REALTIME);
    emit_syscall(fb, module, SYS_CLOCK_GETTIME, &[clock_id, scratch])?;
    let flags = MemFlags::trusted();
    let sec = fb.ins().load(types::I64, flags, scratch, OFF_TIMESPEC);
    let nsec = fb.ins().load(types::I64, flags, scratch, OFF_TIMESPEC + 8);
    let scaled = fb.ins().imul_imm(sec, 1_000_000_000);
    Ok(fb.ins().iadd(scaled, nsec))
}

/// Lay the length-prefixed `ProgramExecuted` record into the scratch buffer with
/// exact-width stores (bit-compatible with [`ck_wire::wire::frame`]): the u64
/// envelope timestamp carries the end ns (nonzero, per the `MA3b` offset-4
/// discipline).
fn frame_record(fb: &mut FunctionBuilder, scratch: Value, start: Value, end: Value) {
    let flags = record_flags();
    let body_len = fb.ins().iconst(types::I32, BODY_LEN);
    fb.ins().store(flags, body_len, scratch, OFF_REC_LEN);
    fb.ins().store(flags, end, scratch, OFF_REC_TS);
    let tag = fb.ins().iconst(types::I8, TAG_PROGRAM_EXECUTED);
    fb.ins().store(flags, tag, scratch, OFF_REC_TAG);
    fb.ins().store(flags, start, scratch, OFF_REC_START);
    fb.ins().store(flags, end, scratch, OFF_REC_END);
}

/// `openat` the meta stream, `write` the framed record, `close` the fd.
fn write_record(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    pointer: Type,
    scratch: Value,
) -> Result<(), CodegenError> {
    let (path_ptr, _len) = super::strings::emit_bytes(fb, module, META_PATH, pointer)?;
    let dirfd = fb.ins().iconst(types::I64, AT_FDCWD);
    let flags = fb.ins().iconst(types::I64, OPEN_FLAGS);
    let mode = fb.ins().iconst(types::I64, OPEN_MODE);
    let fd = emit_syscall(fb, module, SYS_OPENAT, &[dirfd, path_ptr, flags, mode])?;
    let rec_ptr = fb.ins().iadd_imm(scratch, i64::from(OFF_RECORD));
    let rec_len = fb.ins().iconst(types::I64, RECORD_LEN);
    emit_syscall(fb, module, SYS_WRITE, &[fd, rec_ptr, rec_len])?;
    emit_syscall(fb, module, SYS_CLOSE, &[fd])?;
    Ok(())
}

/// Store flags for the record framing: the fields are packed unaligned (the u8
/// tag at 12, the two u64s at 13/21), so the aligned assertion must NOT be set;
/// notrap is safe over the program's own BSS.
fn record_flags() -> MemFlags {
    let mut flags = MemFlags::new();
    flags.set_notrap();
    flags
}

/// The scratch object's base address (one pointer word). Declares the writable,
/// zero-initialized `Linkage::Local` data object on first touch and reuses it
/// after — one object per program, [`SPAN_SIZE`] bytes (the arena/raise-cell
/// precedent).
fn span_scratch_addr(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    pointer: Type,
) -> Result<Value, CodegenError> {
    let existing = match module.declarations().get_name(SPAN_SYMBOL) {
        Some(FuncOrDataId::Data(id)) => Some(id),
        Some(FuncOrDataId::Func(_)) => {
            return Err(CodegenError::Backend(
                "program-span scratch symbol collides with a function".to_owned(),
            ));
        }
        None => None,
    };
    let data_id = if let Some(id) = existing {
        id
    } else {
        let id = module
            .declare_data(SPAN_SYMBOL, Linkage::Local, true, false)
            .map_err(|e| CodegenError::Backend(e.to_string()))?;
        let mut data = DataDescription::new();
        data.define_zeroinit(SPAN_SIZE);
        module
            .define_data(id, &data)
            .map_err(|e| CodegenError::Backend(e.to_string()))?;
        id
    };
    let gv = module.declare_data_in_func(data_id, fb.func);
    Ok(fb.ins().symbol_value(pointer, gv))
}

/// Emit one `ck_syscall(nr, a1..)` to the hand-asm trampoline, zero-padding to
/// the fixed 7-slot arity, and return its `i64` result (the fd for `openat`,
/// discarded for the others) — the same shape [`super::raise`]'s stderr write
/// uses.
fn emit_syscall(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    nr: i64,
    args: &[Value],
) -> Result<Value, CodegenError> {
    let mut all = vec![fb.ins().iconst(types::I64, nr)];
    all.extend_from_slice(args);
    while all.len() < SYSCALL_PARAMS {
        all.push(fb.ins().iconst(types::I64, 0));
    }
    let mut sig = module.make_signature();
    for &value in &all {
        sig.params
            .push(AbiParam::new(fb.func.dfg.value_type(value)));
    }
    sig.returns.push(AbiParam::new(types::I64));
    let func_id = module
        .declare_function(SYSCALL_SYMBOL, Linkage::Import, &sig)
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    let func_ref = module.declare_func_in_func(func_id, fb.func);
    let call = fb.ins().call(func_ref, &all);
    Ok(fb.inst_results(call)[0])
}
