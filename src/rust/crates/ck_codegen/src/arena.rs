//! FS5-Arena's codegen half: the **current-arena cell** data object and the
//! freestanding entry wrapper's **arena install** prologue.
//!
//! The pass owns the allocation desugaring (`ck_lower::lower::alloc_lower` —
//! an armed arena allocation is an ordinary `Call` on the CkLang
//! `Arena::alloc` over the cell, plus the LC10 raise check); codegen
//! contributes exactly two mechanical pieces:
//!
//! 1. the current-arena cell's data object — materialized generically by
//!    [`super::cell::cell_addr`] from a [`floor_ir::ExprKind::CellBase`] node
//!    carrying [`arena_cell::SYMBOL`]/[`arena_cell::SIZE`] (law:
//!    [`ck_lower::arena_cell`]); the writable zero-initialized data object is
//!    defined on first touch, so a program that never allocates never carries
//!    one (bit-for-bit unchanged binaries).
//! 2. [`emit_arena_install`] — the freestanding entry wrapper's prologue when
//!    the program allocates: `call Arena::install()` (an already-emitted user
//!    fn — real lowered CkLang: `mmap` + header stores) and store the
//!    returned region base into the cell. The single-actor interim shape; the
//!    `FS7a` supervisor owns a per-actor arena instead.

use cranelift_codegen::ir::{InstBuilder, MemFlagsData, Type};
use cranelift_frontend::FunctionBuilder;
use cranelift_module::{FuncId, Module};
use cranelift_object::ObjectModule;

use ck_lower::arena_cell;

use super::CodegenError;

/// Emit the freestanding entry wrapper's arena-install prologue:
/// `ck_arena_cell = Arena::install()`. `install` is the already-declared
/// Cranelift id of the CkLang `Arena::install` user fn (no arguments, returning
/// a `Region` by value — its two flattened words `{ offset, size }`, FC-a).
/// Both words are stored into the two-word cell so the synthesized
/// `Arena::alloc` call reads back the whole installed `Region` its callee ABI
/// expects. Runs before the body, so every retargeted `Arena::alloc` call reads
/// an installed arena.
pub(crate) fn emit_arena_install(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    pointer: Type,
    install: FuncId,
) -> Result<(), CodegenError> {
    let func_ref = module.declare_func_in_func(install, fb.func);
    let install_call = fb.ins().call(func_ref, &[]);
    // `Arena::install` returns a `Region` by value: its flattened words
    // `[offset, size]` (FC-a). Store both into the two-word cell (offset at 0,
    // size at 8) so the arena-alloc call can pass the whole `Region`.
    let results = fb.inst_results(install_call);
    let offset = results[0];
    let size = results[1];
    let cell = super::cell::cell_addr(fb, module, pointer, arena_cell::SYMBOL, arena_cell::SIZE)?;
    fb.ins().store(MemFlagsData::trusted(), offset, cell, 0);
    fb.ins().store(MemFlagsData::trusted(), size, cell, 8);
    Ok(())
}
