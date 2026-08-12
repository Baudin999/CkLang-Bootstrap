//! The **one** recurrence — the emitted half of the sanctioned tick grain.
//!
//! Exactly one of these exists per program, in the entry shell, and only when
//! the program registered at least one tick ([`super::tick`]). It is the single
//! unboundedness CkLang's surface deliberately cannot spell: every loop in the
//! language carries a declared bound (`while<N>`, `rec<N>`), so the "fire
//! indefinitely" back-edge lives here, once, and nowhere else.
//!
//! ```text
//! entry:   code = ck_main_body()            // the user's `fn main`
//! scan:    walk the table — is anything active, and what is due first?
//! decide:  nothing active  → done           // the program is finished
//! park:    nanosleep until the earliest due instant, then re-read the clock
//! fire:    walk the table — every due row fires ONCE and is re-anchored to
//!          `now + interval` (the coalesce law: a stall never bursts)
//! done:    return the code
//! ```
//!
//! **Dispatch is a static compare chain over the site tag → a DIRECT call.**
//! Each registration site's arm calls that site's statically-resolved handler
//! with the captures the row carries — a `Region` frame rebuilt from the row's
//! two words plus the `id`. No `FuncAddr` is taken and no `CallIndirect` is
//! emitted, so the no-fn-pointer lock (`plan_actor.md` §5) holds by
//! construction: there is no pointer for anything to store.
//!
//! **The exit code is the program's LAST VALUE.** `fn main`'s tail seeds it and
//! every handler return supersedes it as it fires — the tail-value law extended
//! over the recurrence, not a rule of its own. A program with no tick never
//! reaches this module and returns `fn main`'s value exactly as before.
//!
//! **The fire is a BOUNDARY, and a boundary reports a pending raise.** A
//! handler runs on the actor's own tick (D4), so the whole
//! `ck_beat → ck_serve → ck_turn → ck_drain → receive` chain hangs off the
//! dispatch below and nowhere else. LC10's error-return transform leaves an
//! untrapped raise in the cell and unwinds; if nothing reads the cell here, the
//! raise is simply lost — `ck_turn`'s re-arm never runs, the actor's row stays
//! disarmed, and a program whose last live row that was exits **0** with the
//! failure unreported. That is not the sanctioned crash (`CLAUDE.md`: "another
//! call arrives → crash the system" — bounded, deterministic, LOUD); it is the
//! failure disappearing. So [`emit_settle`] runs the SAME
//! [`super::raise::emit_crash_check`] the entry wrapper's `Return` runs, on the
//! same cell, with the same sink — one law, read at a second boundary, not a
//! second reporting mechanism.

use cranelift_codegen::ir::condcodes::IntCC;
use cranelift_codegen::ir::{Block, BlockArg, InstBuilder, MemFlagsData, Type, Value, types};
use cranelift_frontend::FunctionBuilder;
use cranelift_module::{FuncId, Module};
use cranelift_object::ObjectModule;

use super::raise::CrashSink;
use super::tick::{
    F_ACTIVE, F_CELL_OFFSET, F_CELL_SIZE, F_ID, F_INTERVAL, F_NEXT_DUE, F_SITE, TABLE_BYTES,
    TABLE_SYMBOL, emit_now_ns, emit_sleep_ns, require_word_pointer, row_addr,
};
use super::{CodegenError, cell};

/// The recurrence's blocks. Named for the phase each one is.
#[derive(Clone, Copy)]
struct Blocks {
    /// `(i, any, earliest, code)` — the scan loop head.
    scan: Block,
    /// `(i, any, earliest, code)` — one scanned row.
    scan_row: Block,
    /// `(any, earliest, code)` — park or finish.
    decide: Block,
    /// `(earliest, code)` — the sleep.
    park: Block,
    /// `(i, code, now)` — the fire loop head.
    fire: Block,
    /// `(i, code, now)` — one examined row.
    row: Block,
    /// `(i_next, row_addr, code, now)` — a due row: re-anchor, then dispatch.
    fire_row: Block,
    /// `(i_next, code, now)` — a handler has just returned: report a pending
    /// raise, or carry on round the fire walk.
    settle: Block,
    /// `(code)` — the program's last value.
    done: Block,
}

/// The values every phase reads: the table base and the shared `Region` frame
/// the arms pass their `cell` capture through (one stack slot, rewritten per
/// dispatch — a handler runs to completion before the next one starts).
#[derive(Clone, Copy)]
struct Cx {
    base: Value,
    frame: Value,
    pointer: Type,
}

/// Emit the recurrence in the current block and leave the builder in `done`,
/// returning the program's final exit-code value.
///
/// `program` is the registration sites' handlers plus the program's crash sink
/// — the latter is what [`emit_settle`] reports an escaped raise through, and
/// it is [`CrashSink::None`] for a program that cannot raise at all.
///
/// # Errors
/// [`CodegenError::Backend`] on a non-64-bit target; the syscall emits'
/// failures propagate.
pub(crate) fn emit_drive(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    pointer: Type,
    program: (&[FuncId], CrashSink),
    code: Value,
) -> Result<Value, CodegenError> {
    require_word_pointer(pointer)?;
    let (handlers, sink) = program;
    let cx = Cx {
        base: cell::cell_addr(fb, module, pointer, TABLE_SYMBOL, TABLE_BYTES)?,
        frame: super::value::emit_frame_addr(fb, pointer, 16),
        pointer,
    };
    let blocks = create_blocks(fb);
    let zero = fb.ins().iconst(types::I64, 0);
    let far = fb.ins().iconst(types::I64, i64::MAX);
    jump(fb, blocks.scan, &[zero, zero, far, code]);

    emit_scan(fb, cx, blocks);
    emit_scan_row(fb, cx, blocks);
    emit_decide(fb, blocks);
    emit_park(fb, module, cx, blocks)?;
    emit_fire(fb, cx, blocks);
    emit_row(fb, cx, blocks);
    emit_fire_row(fb, module, cx, (blocks, handlers));
    emit_settle(fb, module, cx, (blocks, sink))?;

    fb.switch_to_block(blocks.done);
    Ok(fb.block_params(blocks.done)[0])
}

/// Create every block with its parameter word list. All params are machine
/// words, so the list is just an arity per block.
fn create_blocks(fb: &mut FunctionBuilder) -> Blocks {
    let mut block = |arity: usize| {
        let b = fb.create_block();
        for _ in 0..arity {
            fb.append_block_param(b, types::I64);
        }
        b
    };
    Blocks {
        scan: block(4),
        scan_row: block(4),
        decide: block(3),
        park: block(2),
        fire: block(3),
        row: block(3),
        fire_row: block(4),
        settle: block(3),
        done: block(1),
    }
}

/// `jump target(args)`.
fn jump(fb: &mut FunctionBuilder, target: Block, args: &[Value]) {
    let args: Vec<BlockArg> = args.iter().copied().map(BlockArg::Value).collect();
    fb.ins().jump(target, &args);
}

/// `brif cond ? then(then_args) : otherwise(else_args)`.
fn branch(
    fb: &mut FunctionBuilder,
    cond: Value,
    then: (Block, &[Value]),
    otherwise: (Block, &[Value]),
) {
    let then_args: Vec<BlockArg> = then.1.iter().copied().map(BlockArg::Value).collect();
    let else_args: Vec<BlockArg> = otherwise.1.iter().copied().map(BlockArg::Value).collect();
    fb.ins()
        .brif(cond, then.0, &then_args, otherwise.0, &else_args);
}

/// The registration count, re-read every pass: a handler may register a further
/// tick, and the next pass must see it.
fn count_of(fb: &mut FunctionBuilder, cx: Cx) -> Value {
    fb.ins()
        .load(types::I64, MemFlagsData::trusted(), cx.base, 0)
}

/// The scan loop head: another row to inspect, or the decision.
fn emit_scan(fb: &mut FunctionBuilder, cx: Cx, blocks: Blocks) {
    fb.switch_to_block(blocks.scan);
    let p = fb.block_params(blocks.scan).to_vec();
    let count = count_of(fb, cx);
    let more = fb.ins().icmp(IntCC::SignedLessThan, p[0], count);
    branch(
        fb,
        more,
        (blocks.scan_row, &p),
        (blocks.decide, &[p[1], p[2], p[3]]),
    );
}

/// One scanned row: fold its `active` word into "anything live?" and its
/// `next_due` into the running earliest instant.
fn emit_scan_row(fb: &mut FunctionBuilder, cx: Cx, blocks: Blocks) {
    fb.switch_to_block(blocks.scan_row);
    let p = fb.block_params(blocks.scan_row).to_vec();
    let (i, any, earliest, code) = (p[0], p[1], p[2], p[3]);
    let row = row_addr(fb, cx.base, i);
    let active = fb
        .ins()
        .load(types::I64, MemFlagsData::trusted(), row, F_ACTIVE);
    let due = fb
        .ins()
        .load(types::I64, MemFlagsData::trusted(), row, F_NEXT_DUE);
    let live = fb.ins().icmp_imm(IntCC::NotEqual, active, 0);
    let any = fb.ins().bor(any, active);
    let candidate = fb.ins().select(live, due, earliest);
    let sooner = fb.ins().icmp(IntCC::SignedLessThan, candidate, earliest);
    let earliest = fb.ins().select(sooner, candidate, earliest);
    let next = fb.ins().iadd_imm(i, 1);
    jump(fb, blocks.scan, &[next, any, earliest, code]);
}

/// Nothing active → the program is finished; otherwise park until the earliest
/// due instant.
fn emit_decide(fb: &mut FunctionBuilder, blocks: Blocks) {
    fb.switch_to_block(blocks.decide);
    let p = fb.block_params(blocks.decide).to_vec();
    let live = fb.ins().icmp_imm(IntCC::NotEqual, p[0], 0);
    branch(
        fb,
        live,
        (blocks.park, &[p[1], p[2]]),
        (blocks.done, &[p[2]]),
    );
}

/// The park: sleep the remaining span, then re-read the clock. `now` is defined
/// here, and `park` dominates the whole fire walk, so every row compares
/// against ONE instant — the at-most-once-per-pass law.
fn emit_park(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    cx: Cx,
    blocks: Blocks,
) -> Result<(), CodegenError> {
    fb.switch_to_block(blocks.park);
    let p = fb.block_params(blocks.park).to_vec();
    let before = emit_now_ns(fb, module, cx.pointer)?;
    let delta = fb.ins().isub(p[0], before);
    emit_sleep_ns(fb, module, cx.pointer, delta)?;
    let now = emit_now_ns(fb, module, cx.pointer)?;
    let zero = fb.ins().iconst(types::I64, 0);
    jump(fb, blocks.fire, &[zero, p[1], now]);
    Ok(())
}

/// The fire loop head: another row to test, or back to the scan.
fn emit_fire(fb: &mut FunctionBuilder, cx: Cx, blocks: Blocks) {
    fb.switch_to_block(blocks.fire);
    let p = fb.block_params(blocks.fire).to_vec();
    let count = count_of(fb, cx);
    let more = fb.ins().icmp(IntCC::SignedLessThan, p[0], count);
    let zero = fb.ins().iconst(types::I64, 0);
    let far = fb.ins().iconst(types::I64, i64::MAX);
    branch(
        fb,
        more,
        (blocks.row, &p),
        (blocks.scan, &[zero, zero, far, p[1]]),
    );
}

/// One examined row: live AND due → fire it; otherwise step past.
fn emit_row(fb: &mut FunctionBuilder, cx: Cx, blocks: Blocks) {
    fb.switch_to_block(blocks.row);
    let p = fb.block_params(blocks.row).to_vec();
    let (i, code, now) = (p[0], p[1], p[2]);
    let row = row_addr(fb, cx.base, i);
    let active = fb
        .ins()
        .load(types::I64, MemFlagsData::trusted(), row, F_ACTIVE);
    let due_at = fb
        .ins()
        .load(types::I64, MemFlagsData::trusted(), row, F_NEXT_DUE);
    let live = fb.ins().icmp_imm(IntCC::NotEqual, active, 0);
    let due = fb.ins().icmp(IntCC::SignedLessThanOrEqual, due_at, now);
    let hit = fb.ins().band(live, due);
    let next = fb.ins().iadd_imm(i, 1);
    branch(
        fb,
        hit,
        (blocks.fire_row, &[next, row, code, now]),
        (blocks.fire, &[next, code, now]),
    );
}

/// A due row: re-anchor it to `now + interval` (missed periods coalesce, never
/// burst), rebuild the handler's `Region` capture, then dispatch.
fn emit_fire_row(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    cx: Cx,
    plan: (Blocks, &[FuncId]),
) {
    let (blocks, handlers) = plan;
    fb.switch_to_block(blocks.fire_row);
    let p = fb.block_params(blocks.fire_row).to_vec();
    let (next, row, code, now) = (p[0], p[1], p[2], p[3]);
    let interval = fb
        .ins()
        .load(types::I64, MemFlagsData::trusted(), row, F_INTERVAL);
    let anchored = fb.ins().iadd(now, interval);
    fb.ins()
        .store(MemFlagsData::trusted(), anchored, row, F_NEXT_DUE);
    for (word, off) in [(0, F_CELL_OFFSET), (8, F_CELL_SIZE)] {
        let value = fb.ins().load(types::I64, MemFlagsData::trusted(), row, off);
        fb.ins()
            .store(MemFlagsData::trusted(), value, cx.frame, word);
    }
    let id = fb
        .ins()
        .load(types::I64, MemFlagsData::trusted(), row, F_ID);
    let site = fb
        .ins()
        .load(types::I64, MemFlagsData::trusted(), row, F_SITE);
    emit_arms(
        fb,
        module,
        cx,
        (blocks, handlers, [site, id, next, code, now]),
    );
}

/// The tick boundary's crash check — the second and last place LC10's raise
/// cell is read.
///
/// Every dispatch lands here, and here only, because the fall-through arm (a
/// site tag no handler owns) never ran user code and so cannot have raised.
/// [`super::raise::emit_crash_check`] is the ENTRY boundary's own emit, reused
/// verbatim: pending tag → write `<error>: <hint>` to stderr and return
/// [`super::raise::CRASH_EXIT`]; clear → fall through and carry on round the
/// fire walk. Reusing it is the point — an escaped handler raise must be
/// indistinguishable from one escaping `fn main`, and two emits that had to be
/// kept in step would drift the first time the report's wording moved.
///
/// A [`CrashSink::None`] program emits nothing at all, so a binary that cannot
/// raise keeps a byte-identical recurrence.
fn emit_settle(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    cx: Cx,
    plan: (Blocks, CrashSink),
) -> Result<(), CodegenError> {
    let (blocks, sink) = plan;
    fb.switch_to_block(blocks.settle);
    let p = fb.block_params(blocks.settle).to_vec();
    super::raise::emit_crash_check(fb, module, cx.pointer, sink)?;
    jump(fb, blocks.fire, &p);
    Ok(())
}

/// The static site-tag compare chain: one arm per registration site, each a
/// DIRECT call to that site's handler. The returning arm goes through
/// [`emit_settle`], never straight back to the fire walk: a handler that raised
/// must be reported before the recurrence takes another step. The fall-through
/// (a tag no site owns — unreachable, but never assumed) ran nothing, so it
/// steps to the next row directly.
fn emit_arms(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    cx: Cx,
    plan: (Blocks, &[FuncId], [Value; 5]),
) {
    let (blocks, handlers, [site, id, next, code, now]) = plan;
    for (tag, handler) in handlers.iter().enumerate() {
        let arm = fb.create_block();
        let otherwise = fb.create_block();
        let tag = i64::try_from(tag).unwrap_or(i64::MAX);
        let hit = fb.ins().icmp_imm(IntCC::Equal, site, tag);
        branch(fb, hit, (arm, &[]), (otherwise, &[]));
        fb.switch_to_block(arm);
        let callee = module.declare_func_in_func(*handler, fb.func);
        let call = fb.ins().call(callee, &[cx.frame, id]);
        let result = fb.inst_results(call)[0];
        jump(fb, blocks.settle, &[next, result, now]);
        fb.switch_to_block(otherwise);
    }
    jump(fb, blocks.fire, &[next, code, now]);
}
