//! FS5-Arena's codegen half: the **current-arena cell** data object and the
//! freestanding entry wrapper's **arena install** prologue.
//!
//! The pass owns the allocation desugaring (`ck_lower::lower::alloc_lower` —
//! an armed arena allocation is an ordinary `Call` on the CkLang
//! `Arena::alloc` over the cell, plus the LC10 raise check); codegen
//! contributes exactly two mechanical pieces:
//!
//! 1. [`arena_cell_addr`] — materialize the cell's address
//!    ([`floor_ir::ExprKind::ArenaSlot`]; law: [`ck_lower::arena_cell`]); the
//!    writable zero-initialized data object is defined on first touch, so a
//!    program that never allocates never carries one (bit-for-bit unchanged
//!    binaries).
//! 2. [`emit_arena_install`] — the freestanding entry wrapper's prologue when
//!    the program allocates: `call Arena::install()` (an already-emitted user
//!    fn — real lowered CkLang: `mmap` + header stores) and store the
//!    returned region base into the cell. The single-actor interim shape; the
//!    `FS7a` supervisor owns a per-actor arena instead.

use cranelift_codegen::ir::{InstBuilder, MemFlags, Type, Value};
use cranelift_frontend::FunctionBuilder;
use cranelift_module::{FuncId, FuncOrDataId, Linkage, Module};
use cranelift_object::ObjectModule;

use ck_lower::arena_cell;

use super::CodegenError;

/// The current-arena cell's address (one pointer word). Declares the
/// writable, zero-initialized `Linkage::Local` data object on first touch and
/// reuses it after — one cell per program, [`arena_cell::SIZE`] bytes.
pub(crate) fn arena_cell_addr(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    pointer: Type,
) -> Result<Value, CodegenError> {
    let existing = match module.declarations().get_name(arena_cell::SYMBOL) {
        Some(FuncOrDataId::Data(id)) => Some(id),
        Some(FuncOrDataId::Func(_)) => {
            return Err(CodegenError::Backend(
                "arena-cell symbol collides with a function".to_owned(),
            ));
        }
        None => None,
    };
    let data_id = if let Some(id) = existing {
        id
    } else {
        let id = module
            .declare_data(arena_cell::SYMBOL, Linkage::Local, true, false)
            .map_err(|e| CodegenError::Backend(e.to_string()))?;
        let mut data = cranelift_module::DataDescription::new();
        data.define_zeroinit(arena_cell::SIZE as usize);
        module
            .define_data(id, &data)
            .map_err(|e| CodegenError::Backend(e.to_string()))?;
        id
    };
    let gv = module.declare_data_in_func(data_id, fb.func);
    Ok(fb.ins().symbol_value(pointer, gv))
}

/// Emit the freestanding entry wrapper's arena-install prologue:
/// `ck_arena_cell = Arena::install()`. `install` is the already-declared
/// Cranelift id of the CkLang `Arena::install` user fn (no arguments, one
/// returned region-base word). Runs before the body, so every retargeted
/// `Arena::alloc` call reads an installed arena.
pub(crate) fn emit_arena_install(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    pointer: Type,
    install: FuncId,
) -> Result<(), CodegenError> {
    let func_ref = module.declare_func_in_func(install, fb.func);
    let install_call = fb.ins().call(func_ref, &[]);
    let region = fb.inst_results(install_call)[0];
    let cell = arena_cell_addr(fb, module, pointer)?;
    fb.ins().store(MemFlags::trusted(), region, cell, 0);
    Ok(())
}
