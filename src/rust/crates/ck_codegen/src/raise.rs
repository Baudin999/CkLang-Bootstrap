//! LC10's codegen half: the **raise cell** data object and the entry-boundary
//! **crash sink**.
//!
//! The pass owns the whole raise/`defer`/`trap` desugaring
//! (`ck_lower::lower::raise_lower` — the error-return transform over
//! [`ck_lower::raise_cell`]); codegen contributes exactly two mechanical
//! pieces:
//!
//! 1. the raise cell's data object — materialized generically by
//!    [`super::cell::cell_addr`] from a [`floor_ir::ExprKind::CellBase`] node
//!    carrying [`raise_cell::SYMBOL`] and the cell's size; the writable
//!    zero-initialized object is defined on first touch, so a program that
//!    never raises never carries one (bit-for-bit unchanged binaries). The
//!    size is a PROGRAM fact since the crash trail landed
//!    (`ck_lower::raise_cell::size_for`), so codegen reads it off the node
//!    the pass already emitted rather than keeping a second copy of it.
//! 2. [`emit_crash_check`] — the boundary check an entry wrapper's `Return`
//!    runs when the program may raise: a pending tag means the raise
//!    propagated past every `trap`, and per the §0 lock that is a **crash to
//!    be observed**, not swallowed — the entry writes `<error>: <hint>` to
//!    stderr and exits [`CRASH_EXIT`]. On the actor/test paths the lowered
//!    CkLang `Supervisor.ck` has already recorded the crash on the meta
//!    stream (`ActorCrashed` + `Despawned { Crashed }`, `FS7b`) before this
//!    boundary reports; the pre-FS8 `ck_rt` upcalls are gone.

use cranelift_codegen::ir::{AbiParam, InstBuilder, MemFlagsData, Type, Value, types};
use cranelift_frontend::FunctionBuilder;
use cranelift_module::{Linkage, Module};
use cranelift_object::ObjectModule;

use ck_lower::floor_ir::{self, ExprKind};
use ck_lower::raise_cell;

use super::CodegenError;

/// The crash exit code an unhandled raise terminates the process with —
/// distinct from every small `-> Int` result the corpus proves (and from 0).
pub const CRASH_EXIT: i64 = 101;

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
    /// The freestanding `fn main` / `ck_entry`: write `<error>: <hint>\n` to
    /// stderr via `ck_syscall`, return [`CRASH_EXIT`] as the entry's result
    /// word. (On the actor/test paths the lowered CkLang `Supervisor.ck` has
    /// already emitted the `ActorCrashed` meta pair by the time this boundary
    /// reports — `FS7b`.)
    FreestandingMain {
        /// The raise cell's byte size, read off the pass's own
        /// [`ExprKind::CellBase`] node ([`raise_cell_size`]). The boundary
        /// must declare the cell at the SAME size the lowered bodies do: the
        /// cell is defined on first touch, and whichever of them the emit
        /// order reaches first wins.
        cell: u32,
    },
}

/// The raise cell's byte size as a lowered body names it, or `None` when the
/// body never touches the cell — the trigger for both the cell's definition
/// and the entry wrapper's boundary check. Isolates THE raise cell among the
/// generic [`ExprKind::CellBase`] nodes by its own [`raise_cell::SYMBOL`]
/// identity (the compiler's internal LC10 error-model cell — never a CkLang
/// stdlib name), not the arena/test cells.
///
/// The **maximum** over the body's nodes, not the first: every node carries the
/// one program-global size, so the fold is a no-op today and cannot silently
/// under-declare the cell if that ever stops being true.
pub(crate) fn raise_cell_size(body: &floor_ir::Body) -> Option<u32> {
    body.iter()
        .filter_map(|e| match &e.kind {
            ExprKind::CellBase { symbol, size } if *symbol == raise_cell::SYMBOL => Some(*size),
            _ => None,
        })
        .max()
}

/// The entry wrapper's crash sink: [`CrashSink::FreestandingMain`] carrying the
/// cell's size when the program (the entry body or any reachable user fn)
/// touches the raise cell, [`CrashSink::None`] otherwise — a raise-free program
/// keeps byte-identical returns.
pub(crate) fn program_sink(body: &floor_ir::Body, user_fns: &[super::UserFn<'_>]) -> CrashSink {
    let cell = std::iter::once(body)
        .chain(user_fns.iter().map(|uf| uf.body))
        .filter_map(raise_cell_size)
        .max();
    cell.map_or(CrashSink::None, |cell| CrashSink::FreestandingMain { cell })
}

/// Emit the boundary check ahead of an entry wrapper's return INSTRUCTION —
/// after its tail has been evaluated, never before (`super::cfg::emit_return`
/// carries why): load the cell's tag; pending → the sink's crash block (which
/// reports and takes the nonzero / recorded exit), clear → fall through to the
/// return itself (the builder is left positioned in the fall-through block).
pub(crate) fn emit_crash_check(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    pointer: Type,
    sink: CrashSink,
) -> Result<(), CodegenError> {
    let CrashSink::FreestandingMain { cell } = sink else {
        return Ok(());
    };
    let addr = super::cell::cell_addr(fb, module, pointer, raise_cell::SYMBOL, cell)?;
    let tag = fb.ins().load(
        types::I64,
        MemFlagsData::trusted(),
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

/// The LC10 **pending-raise tag** word, for a caller that must branch on
/// "did the program die?" rather than report — the entry shell's tick wrapper
/// ([`super::freestanding`]), which must not drive a recurrence after a crash.
///
/// `Ok(None)` for a raise-free program ([`CrashSink::None`]): it has no cell,
/// and declaring one here would put a cell in a binary that never touches it.
///
/// # Errors
/// [`CodegenError::Backend`] if the cell cannot be declared.
pub(crate) fn emit_pending_tag(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &super::UnitMainBody<'_>,
) -> Result<Option<Value>, CodegenError> {
    let CrashSink::FreestandingMain { cell } = inputs.crash else {
        return Ok(None);
    };
    let addr = super::cell::cell_addr(fb, module, inputs.pointer, raise_cell::SYMBOL, cell)?;
    Ok(Some(fb.ins().load(
        types::I64,
        MemFlagsData::trusted(),
        addr,
        word_off(raise_cell::TAG),
    )))
}

/// The cell's report words: `(name_ptr, name_len, hint_ptr, hint_len,
/// span_file, span_start, span_end)`.
fn load_report_words(fb: &mut FunctionBuilder, addr: Value) -> [Value; 7] {
    let word = |fb: &mut FunctionBuilder, off: u32| {
        fb.ins()
            .load(types::I64, MemFlagsData::trusted(), addr, word_off(off))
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
        CrashSink::FreestandingMain { .. } => {
            // `<error>: <hint>\n` to stderr, then the crash exit word (the
            // supervisor/test floors have already put the crash on the meta
            // stream by this point — FS7b).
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
    }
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
