//! The recurring tick — `intrinsic.tick`, the ONE sanctioned non-1:1 grain
//! (`plan_intrinsics.md` §2a, `plan_actor.md` §4, owner-locked).
//!
//! `Floor::tick(handler, cell, id, interval)` does NOT emit an instruction and
//! does NOT run a loop. It **registers**: this module appends one row to a
//! program-wide timer table — pure data — and returns immediately, so control
//! continues at the call site and a second `Floor::tick` elsewhere registers
//! independently rather than nesting inside the first.
//!
//! **The handler is inlined at the registration site, never a stored function
//! pointer** (the no-fn-pointer lock, `plan_actor.md` §5). What the row carries
//! is a **site tag** — a small integer this module hands out per registration
//! site ([`TickSites`]) — and the handler's captures as ordinary words. The one
//! recurrence ([`super::tick_drive`]) turns that tag back into a **direct call**
//! through a static compare chain; no `FuncAddr`, no `CallIndirect`, nothing a
//! pointer could be written into.
//!
//! **The table.** One zero-initialized program-global cell (the generic
//! [`super::cell`] mechanism, exactly as LC10's raise cell and FS5's arena cell
//! use it), declared only by a program that actually registers a tick:
//!
//! | byte | word |
//! |---|---|
//! | 0 | `count` — rows appended so far (a stopped row stays allocated, the `Clock.ck` law) |
//! | 8 | pad, so every row starts 16-byte aligned |
//! | `16 + i*56` | row *i*: `active` · `interval` · `next_due` · `site` · `cell.offset` · `cell.size` · `id` |
//!
//! **Teardown needs no second opcode.** The `TickHandle` this returns IS the
//! machine address of the row's `active` word, so stopping a registration is
//! ordinary CkLang over the memory leaves the floor already has —
//! `Tick.ck`'s `stop(h) = Floor::store::<Int>(Address(h.value), 0)`.
//! `SANCTIONED_OPCODES` still holds exactly one grain.
//!
//! **The module is `pub` for its geometry alone.** [`CAPACITY`], [`ROW_BYTES`],
//! [`HEADER_BYTES`] and [`TABLE_BYTES`] are the ONE store of what the cell
//! measures, so `ckc sizes` prices the bytes this module writes instead of
//! keeping a second copy of the arithmetic that could drift from it. Everything
//! else here stays crate-private — the emit surface is not a public API.

use std::cell::RefCell;

use cranelift_codegen::ir::condcodes::IntCC;
use cranelift_codegen::ir::{InstBuilder, MemFlagsData, TrapCode, Type, Value, types};
use cranelift_frontend::FunctionBuilder;
use cranelift_module::{FuncId, Module};
use cranelift_object::ObjectModule;

use ck_lower::floor_ir::ExprId;
use ck_span::Span;

use super::value::emit_scalar_value;
use super::{CodegenError, LocalSlots, UnitMainBody, cell};

/// The floor **opcode** this module owns. Resolution is opcode-keyed exactly
/// like [`super::format::classify`] and `resolution::syscall_spec` — the fn
/// name never decides, so no stdlib-name arm exists anywhere.
pub(crate) const OP_TICK: &str = "tick";

/// The timer table's cell symbol.
pub(super) const TABLE_SYMBOL: &str = "ck_tick_table";

/// Bytes before row 0: the `count` word plus one pad word, so each 56-byte row
/// starts on a 16-byte boundary.
///
/// Public: this module is the ONE store of the table's geometry, so the size
/// query reports what the emitter writes instead of keeping a second copy that
/// could drift.
pub const HEADER_BYTES: u32 = 16;

/// Bytes per row — seven words (`Clock.ck`'s entry width, same reasons):
/// `active` · `interval` · `next_due` · `site` · `cell.offset` · `cell.size` ·
/// `id`. Public for the same reason as [`HEADER_BYTES`].
pub const ROW_BYTES: u32 = 56;

/// How many registrations one program may hold live at once. Bounded like
/// everything else: the 65th registration traps rather than overwriting a live
/// row or growing (there is no allocator here — the table is a static cell).
/// Public for the same reason as [`HEADER_BYTES`].
pub const CAPACITY: u32 = 64;

/// The cell's byte size. Public for the same reason as [`HEADER_BYTES`].
pub const TABLE_BYTES: u32 = HEADER_BYTES + CAPACITY * ROW_BYTES;

/// Row field byte offsets.
pub(super) const F_ACTIVE: i32 = 0;
pub(super) const F_INTERVAL: i32 = 8;
pub(super) const F_NEXT_DUE: i32 = 16;
pub(super) const F_SITE: i32 = 24;
pub(super) const F_CELL_OFFSET: i32 = 32;
pub(super) const F_CELL_SIZE: i32 = 40;
pub(super) const F_ID: i32 = 48;

/// Nanoseconds per second — the floor's one time unit (`Time.ck`).
pub(super) const NS_PER_SEC: i64 = 1_000_000_000;

/// `CLOCK_REALTIME`, the same clock `Time::now()` reads, so an app that compares
/// a tick's cadence against `Time::now()` is comparing one clock with itself.
pub(super) const CLOCK_REALTIME: i64 = 0;

/// `clock_gettime` / `nanosleep` — the OS floor the grain's emission grounds in
/// (`plan_actor.md` §4). Same numbers as `resolution::syscall_by_opcode`'s rows;
/// the recurrence is emitted, not called from CkLang, so it names them here.
pub(super) const SYS_CLOCK_GETTIME: i64 = 228;
pub(super) const SYS_NANOSLEEP: i64 = 35;

/// The table is full — a 65th live registration. A trap, never a silent
/// overwrite of a live row.
const TABLE_FULL: TrapCode = TrapCode::unwrap_user(2);

/// The program's tick **registration sites**, numbered in emission order.
///
/// Interior mutability because the sites are discovered while emitting bodies —
/// a `Floor::tick` may sit in any user fn as well as in `fn main` — and
/// [`UnitMainBody`] is a `Copy` snapshot threaded by shared reference.
#[derive(Debug, Default)]
pub(crate) struct TickSites {
    handlers: RefCell<Vec<FuncId>>,
}

impl TickSites {
    /// Number this registration site and record the handler its arm calls.
    fn number(&self, handler: FuncId) -> i64 {
        let mut handlers = self.handlers.borrow_mut();
        handlers.push(handler);
        i64::try_from(handlers.len()).unwrap_or(i64::MAX) - 1
    }

    /// The per-site handlers, indexed by site tag — the arm table the
    /// recurrence compiles into a static compare chain.
    pub(crate) fn handlers(&self) -> Vec<FuncId> {
        self.handlers.borrow().clone()
    }
}

/// Emit one **registration**: append a row to the timer table and yield the
/// `TickHandle` — the address of the row's `active` word.
///
/// Everything here is a store into data. There is no call, no jump and no
/// waiting, which is what makes the leaf "returns immediately" true by
/// construction rather than by convention.
pub(super) fn emit_register(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    call: (&[ExprId], Span),
) -> Result<Value, CodegenError> {
    let (args, span) = call;
    let [handler, region, id, interval] = args else {
        return Err(CodegenError::Unsupported(span));
    };
    let sites = inputs.ticks.ok_or(CodegenError::Unsupported(span))?;
    require_word_pointer(inputs.pointer)?;
    let site = sites.number(handler_func(module, inputs, *handler, span)?);
    // The `cell` capture crosses as a by-ref record (one pointer to its
    // two-word frame, the FC-a law); the ROW keeps the two words themselves —
    // a frame address would dangle the moment the registering fn returned.
    let frame = emit_scalar_value(fb, module, inputs, locals, *region)?;
    let base_word = fb.ins().load(types::I64, MemFlagsData::trusted(), frame, 0);
    let size_word = fb.ins().load(types::I64, MemFlagsData::trusted(), frame, 8);
    let id = emit_scalar_value(fb, module, inputs, locals, *id)?;
    let interval = emit_scalar_value(fb, module, inputs, locals, *interval)?;

    let base = cell::cell_addr(fb, module, inputs.pointer, TABLE_SYMBOL, TABLE_BYTES)?;
    let count = fb.ins().load(types::I64, MemFlagsData::trusted(), base, 0);
    let cap = fb.ins().iconst(types::I64, i64::from(CAPACITY));
    let full = fb.ins().icmp(IntCC::SignedGreaterThanOrEqual, count, cap);
    fb.ins().trapnz(full, TABLE_FULL);
    let row = row_addr(fb, base, count);
    let due = {
        let now = emit_now_ns(fb, module, inputs.pointer)?;
        fb.ins().iadd(now, interval)
    };
    let one = fb.ins().iconst(types::I64, 1);
    let tag = fb.ins().iconst(types::I64, site);
    for (value, off) in [
        (one, F_ACTIVE),
        (interval, F_INTERVAL),
        (due, F_NEXT_DUE),
        (tag, F_SITE),
        (base_word, F_CELL_OFFSET),
        (size_word, F_CELL_SIZE),
        (id, F_ID),
    ] {
        fb.ins().store(MemFlagsData::trusted(), value, row, off);
    }
    let next = fb.ins().iadd(count, one);
    fb.ins().store(MemFlagsData::trusted(), next, base, 0);
    Ok(row)
}

/// The address of row `index` — `base + 16 + index*56`.
pub(super) fn row_addr(fb: &mut FunctionBuilder, base: Value, index: Value) -> Value {
    let stride = fb.ins().iconst(types::I64, i64::from(ROW_BYTES));
    let scaled = fb.ins().imul(index, stride);
    let header = fb.ins().iconst(types::I64, i64::from(HEADER_BYTES));
    let offset = fb.ins().iadd(scaled, header);
    fb.ins().iadd(base, offset)
}

/// Resolve the handler argument to the emitted function its site's arm calls.
///
/// The argument is a bare `Ref(Item(Fn))` — the same shape every direct call
/// resolves through ([`super::user_fn_callee`]) — and the driver's reachability
/// walk already discovered it, so it is among the emitted user fns. Its
/// signature is then CHECKED against the leaf's declared
/// `Fn(Region, Int) -> Int`: one pointer word for the by-ref `Region`, one
/// `i64` id, one `i64` result. A mismatch is honest `Unsupported`, never a
/// call Cranelift would reject later.
fn handler_func(
    module: &ObjectModule,
    inputs: &UnitMainBody<'_>,
    handler: ExprId,
    span: Span,
) -> Result<FuncId, CodegenError> {
    let fn_id = super::user_fn_callee(inputs, handler).ok_or(CodegenError::Unsupported(span))?;
    let func = *inputs
        .user_fns
        .get(&fn_id)
        .ok_or(CodegenError::Unsupported(span))?;
    let sig = &module.declarations().get_function_decl(func).signature;
    let params: Vec<Type> = sig.params.iter().map(|p| p.value_type).collect();
    let returns: Vec<Type> = sig.returns.iter().map(|r| r.value_type).collect();
    if params != [inputs.pointer, types::I64] || returns != [types::I64] {
        return Err(CodegenError::Unsupported(span));
    }
    Ok(func)
}

/// The recurrence does its own word arithmetic over addresses, so it holds only
/// where a pointer IS the machine word (the freestanding x86-64 target). Any
/// other target is a backend invariant break, said out loud.
pub(super) fn require_word_pointer(pointer: Type) -> Result<(), CodegenError> {
    if pointer == types::I64 {
        return Ok(());
    }
    Err(CodegenError::Backend(format!(
        "the recurring tick needs a 64-bit machine word; this target's pointer is {pointer}"
    )))
}

/// Nanoseconds since the epoch — one `clock_gettime` into a stack `timespec`,
/// composed `sec * 1e9 + nsec`. The emitted twin of `Time::now()`
/// (`tests/corpus/stdlib/Time.ck`), reading the same clock.
pub(super) fn emit_now_ns(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    pointer: Type,
) -> Result<Value, CodegenError> {
    let ts = super::value::emit_frame_addr(fb, pointer, 16);
    let clock = fb.ins().iconst(types::I64, CLOCK_REALTIME);
    super::call::emit_raw_syscall(fb, module, SYS_CLOCK_GETTIME, &[clock, ts])?;
    let sec = fb.ins().load(types::I64, MemFlagsData::trusted(), ts, 0);
    let nsec = fb.ins().load(types::I64, MemFlagsData::trusted(), ts, 8);
    let scale = fb.ins().iconst(types::I64, NS_PER_SEC);
    let scaled = fb.ins().imul(sec, scale);
    Ok(fb.ins().iadd(scaled, nsec))
}

/// Park the kernel for `ns` nanoseconds — one `nanosleep` over a stack
/// `timespec`. A non-positive `ns` clamps to zero (the kernel returns at once);
/// nothing spins, because every fired row is re-anchored to `now + interval`,
/// so the next due instant is always in the future. Unlike `Time::sleep`, this
/// splits `sec`/`nsec` and therefore carries no sub-second ceiling.
pub(super) fn emit_sleep_ns(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    pointer: Type,
    ns: Value,
) -> Result<(), CodegenError> {
    let zero = fb.ins().iconst(types::I64, 0);
    let positive = fb.ins().icmp(IntCC::SignedGreaterThan, ns, zero);
    let wait = fb.ins().select(positive, ns, zero);
    let scale = fb.ins().iconst(types::I64, NS_PER_SEC);
    let sec = fb.ins().sdiv(wait, scale);
    let nsec = fb.ins().srem(wait, scale);
    let req = super::value::emit_frame_addr(fb, pointer, 16);
    fb.ins().store(MemFlagsData::trusted(), sec, req, 0);
    fb.ins().store(MemFlagsData::trusted(), nsec, req, 8);
    super::call::emit_raw_syscall(fb, module, SYS_NANOSLEEP, &[req, zero])?;
    Ok(())
}
