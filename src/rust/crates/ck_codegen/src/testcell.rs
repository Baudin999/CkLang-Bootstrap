//! FS-test's codegen sliver: the **test cell** data object — the one
//! mechanical piece the test floor adds to the backend.
//!
//! The pass owns every test-floor desugaring (`ck_lower::lower::test_lower` —
//! the `Test.ck`/`Assert.ck` special forms are cell `Load`/`Store`s plus the
//! LC4 byte-copy loop, all existing primitives); codegen contributes exactly
//! [`test_cell_addr`], the [`ck_lower::floor_ir::ExprKind::TestSlot`] address
//! (law: [`ck_lower::test_cell`]) — the `ck_arena_cell` shape, two words.

use cranelift_codegen::ir::{InstBuilder, Type, Value};
use cranelift_frontend::FunctionBuilder;
use cranelift_module::{FuncOrDataId, Linkage, Module};
use cranelift_object::ObjectModule;

use ck_lower::test_cell;

use super::CodegenError;

/// The test cell's address (two pointer words: the running test's head and
/// entries regions). Declares the writable, zero-initialized `Linkage::Local`
/// data object on first touch and reuses it after — one cell per program,
/// [`test_cell::SIZE`] bytes.
pub(crate) fn test_cell_addr(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    pointer: Type,
) -> Result<Value, CodegenError> {
    let existing = match module.declarations().get_name(test_cell::SYMBOL) {
        Some(FuncOrDataId::Data(id)) => Some(id),
        Some(FuncOrDataId::Func(_)) => {
            return Err(CodegenError::Backend(
                "test-cell symbol collides with a function".to_owned(),
            ));
        }
        None => None,
    };
    let data_id = if let Some(id) = existing {
        id
    } else {
        let id = module
            .declare_data(test_cell::SYMBOL, Linkage::Local, true, false)
            .map_err(|e| CodegenError::Backend(e.to_string()))?;
        let mut data = cranelift_module::DataDescription::new();
        data.define_zeroinit(test_cell::SIZE as usize);
        module
            .define_data(id, &data)
            .map_err(|e| CodegenError::Backend(e.to_string()))?;
        id
    };
    let gv = module.declare_data_in_func(data_id, fb.func);
    Ok(fb.ins().symbol_value(pointer, gv))
}
