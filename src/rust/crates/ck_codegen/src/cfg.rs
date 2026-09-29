//! The **Floor CFG → Cranelift walk** — the mechanical block-for-block
//! translation every entry wrapper shares, split out of [`crate`] so that file
//! stays under the R3 per-file line cap.
//!
//! One Cranelift block per Floor block, emitted in id order: params bound into
//! the body's [`LocalSlots`], then the straight-line statements, then the
//! terminator (`Jump` → `jump`, `Branch` → `brif`, `Trap` → `trap`, `Return` →
//! the wrapper's [`ReturnMode`]). Nothing here decides anything — the pass
//! (`ck_lower`) already laid the CFG; this is the 1:1 emission of it.
//!
//! **Block params are the argument's shape.** A param-carrying block (a `match`
//! / `if` merge, a loop head) gets its Cranelift params appended at the FIRST
//! jump into it — typed *and* split by the values that jump carries, because
//! the pass's block order guarantees every predecessor precedes its target. The
//! split matters: a param binds the same word list a `let` binds
//! ([`crate::binding::value_words`]), so a `String` param takes its
//! `(ptr, len)` pair rather than being asked for one word it does not have.

use std::cmp::Ordering;

use cranelift_codegen::ir::{Block, BlockArg, InstBuilder, MemFlagsData, Value, types};
use cranelift_frontend::FunctionBuilder;
use cranelift_object::ObjectModule;

use ck_span::Span;

use ck_lower::floor_ir::{BlockData, ExprId, StmtKind, Terminator};

use super::{
    CodegenError, EXHAUSTIVE_FALLTHROUGH, LocalSlots, UnitMainBody, arg, binding, emit_effect,
    raise, value,
};

/// How a Floor [`Terminator::Return`] materializes in the enclosing entry
/// wrapper. The Floor IR carries the tail expression; the wrapper decides
/// whether it is a **value** (a `-> Int` entry, a value-returning user fn) or
/// an **effect-position** tail (a `-> Unit` body's trailing call) — exactly
/// where that decision lived before LC2.
#[derive(Clone, Copy)]
pub(crate) enum ReturnMode {
    /// The freestanding `-> Unit` `ck_entry`: tail for effect, `return 0:i64`.
    UnitZeroWord,
    /// A value return (`-> Int` freestanding entry, a value-returning user
    /// fn): the tail is required and returns as the single result word.
    ValueWord,
    /// A **multi-word POD** value return (FC-a records, FC-b mixed unions): the
    /// tail is a frame base pointer; the wrapper loads its fully flattened word
    /// sequence off the base and returns that list, the by-value crossing the
    /// caller repacks.
    ValueWords,
    /// A void return (an actor/test behavior fn, a `Unit` user fn): tail for
    /// effect, `return` with no values.
    UnitVoid,
}

/// The mechanical Floor CFG → Cranelift walk every entry wrapper shares. Called
/// with the builder positioned in the wrapper's (already sealed) entry block,
/// after its preamble (boot call / parameter binds): creates
/// one Cranelift block per Floor block, jumps into the Floor entry, then emits
/// each block in id order — params bound into `locals`, statements, then the
/// terminator (`Jump` → `jump`, `Branch` → `brif`, `Trap` → `trap`, `Return` →
/// the wrapper's [`ReturnMode`]). Block params are appended at the first jump
/// into a block (the pass guarantees every predecessor precedes its target),
/// typed by the argument values. Seals every block at the end (the full CFG is
/// known).
pub(crate) fn emit_cfg_body(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &mut LocalSlots,
    mode: ReturnMode,
) -> Result<(), CodegenError> {
    let body = inputs.body;
    let blocks: Vec<Block> = body.blocks().iter().map(|_| fb.create_block()).collect();
    let mut widths: ParamWidths = vec![Vec::new(); blocks.len()];
    fb.ins().jump(blocks[0], &[]);
    for (i, (data, block)) in body.blocks().iter().zip(&blocks).enumerate() {
        fb.switch_to_block(*block);
        bind_block_params(fb, *block, data, (locals, &widths[i]))?;
        for stmt in &data.stmts {
            match &stmt.kind {
                StmtKind::Let { binding, value } => {
                    binding::emit_let(fb, module, inputs, locals, (binding, *value, stmt.span))?;
                }
                StmtKind::Expr(e) => emit_effect(fb, module, inputs, locals, *e)?,
                StmtKind::Unsupported => return Err(CodegenError::Unsupported(stmt.span)),
            }
        }
        emit_terminator(
            fb,
            module,
            inputs,
            locals,
            (data, &blocks, &mut widths),
            mode,
        )?;
    }
    fb.seal_all_blocks();
    Ok(())
}

/// How many Cranelift words each Floor block param claimed, per Floor block —
/// recorded by the FIRST jump into that block and read back by
/// [`bind_block_params`] to redistribute the Cranelift params over the Floor
/// ones. A `String` param claims two words (`(ptr, len)`), every other value
/// one; the split is the argument's, never re-derived, for the same reason the
/// param *types* are the argument's.
///
/// Empty for a block no jump has reached yet, and for the (majority) blocks
/// that carry no params at all.
type ParamWidths = Vec<Vec<usize>>;

/// Bind a Floor block's params (synthetic locals) to the Cranelift block's
/// param values, so a `Ref` to a merge param reads like any local. `bindings`
/// is `(the slot map, the per-param word split the first jump recorded)`.
///
/// A param is **not** one word: it binds exactly what its arms jumped in with,
/// so a `String` param takes the two `(ptr, len)` words and reads back as the
/// two-word local it is. A count mismatch means the pass emitted a
/// param-carrying block with no preceding jump — a lowering invariant break,
/// not a user error.
fn bind_block_params(
    fb: &FunctionBuilder,
    block: Block,
    data: &BlockData,
    bindings: (&mut LocalSlots, &[usize]),
) -> Result<(), CodegenError> {
    let (locals, widths) = bindings;
    if data.params.is_empty() {
        return Ok(());
    }
    let values: Vec<Value> = fb.block_params(block).to_vec();
    if widths.len() != data.params.len() || values.len() != widths.iter().sum::<usize>() {
        return Err(CodegenError::Backend(format!(
            "floor block declares {} params but {} word(s) in {} group(s) were materialized \
             by its predecessors",
            data.params.len(),
            values.len(),
            widths.len(),
        )));
    }
    let mut cursor = 0;
    for (local, width) in data.params.iter().zip(widths) {
        locals.insert(*local, values[cursor..cursor + width].to_vec());
        cursor += width;
    }
    Ok(())
}

/// Emit one Floor block's terminator — the mechanical 1:1 map onto Cranelift
/// terminators. `parts` is `(the block's data, the Floor→Cranelift block map,
/// the per-block param word split every jump fills in)`.
fn emit_terminator(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &mut LocalSlots,
    parts: (&BlockData, &[Block], &mut ParamWidths),
    mode: ReturnMode,
) -> Result<(), CodegenError> {
    let (data, blocks, widths) = parts;
    match &data.terminator {
        Terminator::Jump { block, args } => {
            let target = blocks[block.0 as usize];
            // Each argument crosses as the word list it would BIND as — the one
            // slot law `let` uses ([`binding::value_words`]), so a `String` arm
            // value carries its `(ptr, len)` pair into the merge instead of
            // being asked for a single word it does not have.
            let mut vals = Vec::with_capacity(args.len());
            let mut split = Vec::with_capacity(args.len());
            for &arg in args {
                let words = binding::value_words(fb, module, inputs, locals, arg)?;
                split.push(words.len());
                vals.extend(words);
            }
            // First jump into a param-carrying block materializes its params,
            // typed AND split by the argument values (the pass's block order
            // guarantees every jump precedes the switch to its target).
            if fb.block_params(target).is_empty() {
                for v in &vals {
                    fb.append_block_param(target, fb.func.dfg.value_type(*v));
                }
                widths[block.0 as usize] = split;
            }
            let block_args: Vec<BlockArg> = vals.into_iter().map(BlockArg::Value).collect();
            fb.ins().jump(target, &block_args);
        }
        Terminator::Branch {
            cond,
            then_block,
            else_block,
        } => {
            let c = value::emit_scalar_value(fb, module, inputs, locals, *cond)?;
            fb.ins().brif(
                c,
                blocks[then_block.0 as usize],
                &[],
                blocks[else_block.0 as usize],
                &[],
            );
        }
        Terminator::Trap => {
            fb.ins().trap(EXHAUSTIVE_FALLTHROUGH);
        }
        Terminator::Return(operand) => {
            emit_return(fb, module, inputs, locals, (*operand, data.span), mode)?;
        }
        Terminator::Propagate => emit_propagate(fb, module, inputs)?,
    }
    Ok(())
}

/// Fall off the frame with a raise pending ([`Terminator::Propagate`]): a zero
/// in every return slot the signature declares, which nobody reads because the
/// caller checks the raise cell first. An entry wrapper checks the cell here
/// too, so the pending raise is reported at its boundary as on any return.
fn emit_propagate(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
) -> Result<(), CodegenError> {
    raise::emit_crash_check(fb, module, inputs.pointer, inputs.crash)?;
    let slots: Vec<types::Type> = fb
        .func
        .signature
        .returns
        .iter()
        .map(|p| p.value_type)
        .collect();
    let zeros: Vec<Value> = slots
        .into_iter()
        .map(|ty| match ty {
            types::F32 => fb.ins().f32const(0.0),
            types::F64 => fb.ins().f64const(0.0),
            int => fb.ins().iconst(int, 0),
        })
        .collect();
    fb.ins().return_(&zeros);
    Ok(())
}

/// Emit one Floor `Return` in the enclosing wrapper's [`ReturnMode`] (see the
/// enum for the shapes). `parts` is `(the tail expression, the block span)`.
fn emit_return(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &mut LocalSlots,
    parts: (Option<ExprId>, Span),
    mode: ReturnMode,
) -> Result<(), CodegenError> {
    let (operand, span) = parts;
    // LC10 boundary: an entry wrapper of a may-raise program checks the raise
    // cell before its normal return — a pending raise propagated past every
    // `trap` is a crash to report, never a silent exit 0.
    //
    // The check is emitted AFTER the tail, once per mode, and that placement is
    // the whole point. It used to sit here, ahead of the `match`: "before the
    // return" was read as "before the return is EMITTED", and the tail is part
    // of that emission. A tail that is itself the raising call therefore ran
    // after its own boundary check had already loaded a clear tag, and the
    // program exited with the propagation dummy instead of `CRASH_EXIT` —
    // `a_loop_bound_raise_in_the_entry_tail_is_reported`. The pass's own
    // post-call check (`ck_lower::lower::raise_lower::lower_tail`) hid that for
    // a `Panic::raise` tail, because it binds such a call to a temp and checks
    // inside the block; a `while<N>` bound raise seeds no may-raise fn, gets no
    // in-block check, and rode the tail slot straight out.
    //
    // The Unit-shaped modes run the tail (if any) for effect; the value mode
    // requires it as the returned word.
    match mode {
        ReturnMode::UnitZeroWord => {
            if let Some(e) = operand {
                emit_effect(fb, module, inputs, locals, e)?;
            }
            raise::emit_crash_check(fb, module, inputs.pointer, inputs.crash)?;
            let zero = fb.ins().iconst(types::I64, 0);
            fb.ins().return_(&[zero]);
        }
        ReturnMode::ValueWord => {
            let e = operand.ok_or(CodegenError::Unsupported(span))?;
            let mut value = value::emit_scalar_value(fb, module, inputs, locals, e)?;
            raise::emit_crash_check(fb, module, inputs.pointer, inputs.crash)?;
            // ABI-width consistency: a narrow-scalar-returning body (a `u8`
            // registry id) whose tail materialized at a different int width
            // (the raise propagation's `i64` dummy, a widened intermediate)
            // reduces/extends to the DECLARED return type — the signature is
            // the contract, the value follows it.
            if let [ret] = fb.func.signature.returns.as_slice() {
                let want = ret.value_type;
                let have = fb.func.dfg.value_type(value);
                if want != have && want.is_int() && have.is_int() {
                    value = match have.bytes().cmp(&want.bytes()) {
                        Ordering::Greater => fb.ins().ireduce(want, value),
                        Ordering::Less => fb.ins().uextend(want, value),
                        Ordering::Equal => value,
                    };
                }
            }
            fb.ins().return_(&[value]);
        }
        ReturnMode::ValueWords => {
            let e = operand.ok_or(CodegenError::Unsupported(span))?;
            emit_value_words_return(fb, module, inputs, locals, (e, span))?;
        }
        ReturnMode::UnitVoid => {
            if let Some(e) = operand {
                emit_effect(fb, module, inputs, locals, e)?;
            }
            raise::emit_crash_check(fb, module, inputs.pointer, inputs.crash)?;
            fb.ins().return_(&[]);
        }
    }
    Ok(())
}

/// Emit a **multi-word by-value return** ([`ReturnMode::ValueWords`]) — a record's
/// flattened words or a `String`'s `(ptr, len)` pair. The return value's words are
/// materialized the ONE generic way every other consumption position uses
/// ([`arg::store_value_at`]): a record literal stores its fields, a flat multi-word
/// value (a `String`, produced by the newtype ctor's frame→flat bridge) stores its
/// words — never a base-pointer-only assumption. Selection is on the value's shape,
/// never a type name. A too-wide result materializes straight into the caller's
/// return area; a register result into a fresh frame whose words are then loaded
/// back into the return slots.
fn emit_value_words_return(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &mut LocalSlots,
    parts: (ExprId, Span),
) -> Result<(), CodegenError> {
    let (e, span) = parts;
    let ty = inputs
        .body
        .type_of(e)
        .ok_or(CodegenError::Unsupported(span))?;
    let words = value::ret_flat_words(inputs.body, ty, inputs.pointer)
        .ok_or(CodegenError::Unsupported(span))?;
    if let Some(area) = inputs.ret_area {
        arg::store_value_at(fb, module, inputs, locals, e, area, 0)?;
        raise::emit_crash_check(fb, module, inputs.pointer, inputs.crash)?;
        fb.ins().return_(&[]);
        return Ok(());
    }
    // Register convention: the frame spans every flat word (its size is the widest
    // word's end); materialize into it, then load the words into the return slots.
    let size = words
        .iter()
        .map(|(off, wty)| u32::try_from(*off).unwrap_or(0) + wty.bytes())
        .max()
        .unwrap_or(0);
    let scratch = value::emit_frame_addr(fb, inputs.pointer, size);
    arg::store_value_at(fb, module, inputs, locals, e, scratch, 0)?;
    let rets: Vec<Value> = words
        .iter()
        .map(|(off, wty)| fb.ins().load(*wty, MemFlagsData::trusted(), scratch, *off))
        .collect();
    raise::emit_crash_check(fb, module, inputs.pointer, inputs.crash)?;
    fb.ins().return_(&rets);
    Ok(())
}
