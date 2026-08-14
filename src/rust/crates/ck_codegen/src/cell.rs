//! The **program-global cell** codegen primitive — the one generic mechanism
//! behind every [`ck_lower::floor_ir::ExprKind::CellBase`] node.
//!
//! A cell is a named, writable, zero-initialized `Linkage::Local` data object,
//! one per symbol, defined on first touch. The cell laws — LC10's raise cell
//! ([`ck_lower::raise_cell`]), FS5-Arena's current-arena cell
//! ([`ck_lower::arena_cell`]), and #43's program plex
//! ([`ck_lower::program_plex`]) — all materialize through this one function;
//! the node carries the cell's `(symbol, size)` as data, so nothing here
//! switches on which cell it is. (FS-test's ambient two-`Region` test cell was
//! the fourth, and slice 3d deleted it: the run's verdicts live in an actor's
//! own state, and an actor is not a cell.) A program that never touches a given cell never
//! declares one (bit-for-bit unchanged binaries).

use cranelift_codegen::ir::{InstBuilder, Type, Value};
use cranelift_frontend::FunctionBuilder;
use cranelift_module::{FuncOrDataId, Linkage, Module};
use cranelift_object::ObjectModule;

use super::CodegenError;

/// Materialize a program-global cell's base address (one pointer word).
/// Declares the writable, zero-initialized `Linkage::Local` data object named
/// `symbol` (of `size` bytes) on first touch and reuses it after — one cell
/// per symbol.
pub(crate) fn cell_addr(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    pointer: Type,
    symbol: &'static str,
    size: u32,
) -> Result<Value, CodegenError> {
    let existing = match module.declarations().get_name(symbol) {
        Some(FuncOrDataId::Data(id)) => Some(id),
        Some(FuncOrDataId::Func(_)) => {
            return Err(CodegenError::Backend(format!(
                "cell symbol `{symbol}` collides with a function"
            )));
        }
        None => None,
    };
    let data_id = if let Some(id) = existing {
        id
    } else {
        let id = module
            .declare_data(symbol, Linkage::Local, true, false)
            .map_err(|e| CodegenError::Backend(e.to_string()))?;
        let mut data = cranelift_module::DataDescription::new();
        data.define_zeroinit(size as usize);
        module
            .define_data(id, &data)
            .map_err(|e| CodegenError::Backend(e.to_string()))?;
        id
    };
    let gv = module.declare_data_in_func(data_id, fb.func);
    Ok(fb.ins().symbol_value(pointer, gv))
}
