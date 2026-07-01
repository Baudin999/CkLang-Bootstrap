//! The **freestanding** (FS1) `fn main` object emit — split out of the codegen
//! root so it stays under the file-LoC cap.
//!
//! Where [`super::emit_fn_main_object`] emits a libc-linked `main` that calls the
//! `ck_rt` floor (`ck_rt_boot` / `ck_rt_exit_code`), this emits a single exported
//! `ck_entry` that references **no** libc and **no** `ck_rt` symbol — the whole
//! program in a no-libc/no-std binary (`stdlib.md` §7). The hand-asm `_start` in
//! the linked crt (`crt/ck_start.s`) calls `ck_entry` and forwards its `i64`
//! return as the `exit_group` status; the object is linked
//! `cc -nostdlib -static -no-pie <obj> ck_start.o`
//! (`ck_driver::link::link_executable_freestanding_at`), yielding an ELF with an
//! empty `NEEDED` and no undefined symbols.

use cranelift_codegen::ir::{AbiParam, InstBuilder, types};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
use cranelift_module::{Linkage, Module, default_libcall_names};
use cranelift_object::{ObjectBuilder, ObjectModule};

use crate::floor_ir::{self, ExprKind};

use super::{CodegenError, host_isa_with};

/// The freestanding program entry (FS1): the symbol the hand-asm `_start` calls,
/// whose `i64` return is forwarded as the process exit code. `Linkage::Export` so
/// `_start` (a separate object) resolves it at link time.
const FREESTANDING_ENTRY_SYMBOL: &str = "ck_entry";

/// Emit the freestanding object for a `-> Unit` `fn main`: a single exported
/// `ck_entry` function returning `0`, referencing no libc and no `ck_rt` symbol.
///
/// FS1 scope is the pinned bare `fn main() -> Unit {}`: the body must lower to an
/// **empty block** (no statements, no tail). A non-empty body would need floor
/// symbols (stdout is FS2, arena is FS5), which a freestanding binary does not
/// carry yet — so a non-empty body is [`CodegenError::Unsupported`] here (it stays
/// on the libc + `ck_rt` link, `stdlib.md` §8 staging).
///
/// # Errors
/// [`CodegenError::Unsupported`] if `body` is not an empty block (outside FS1's
/// frame); [`CodegenError::Backend`] if Cranelift fails to build the ISA or emit.
pub fn emit_fn_main_object_freestanding(
    body: &floor_ir::Body,
    src: &str,
) -> Result<Vec<u8>, CodegenError> {
    let _ = src; // an empty body reads no literal bytes; kept for a uniform signature.
    let root = body.expr(body.root());
    let is_empty_block = matches!(
        &root.kind,
        ExprKind::Block { stmts, tail } if stmts.is_empty() && tail.is_none()
    );
    if !is_empty_block {
        return Err(CodegenError::Unsupported(root.span));
    }

    // Non-PIC (`is_pic = false`): the object is linked `-no-pie -static` into a
    // non-PIE static ELF, so non-PIC code keeps the entry a plain direct call.
    let isa = host_isa_with(false)?;
    let object_builder = ObjectBuilder::new(isa, "ck_program", default_libcall_names())
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    let mut module = ObjectModule::new(object_builder);

    let mut sig = module.make_signature();
    sig.returns.push(AbiParam::new(types::I64));
    let entry_id = module
        .declare_function(FREESTANDING_ENTRY_SYMBOL, Linkage::Export, &sig)
        .map_err(|e| CodegenError::Backend(e.to_string()))?;

    let mut ctx = module.make_context();
    ctx.func.signature = sig;
    let mut fb_ctx = FunctionBuilderContext::new();
    {
        let mut fb = FunctionBuilder::new(&mut ctx.func, &mut fb_ctx);
        let block = fb.create_block();
        fb.switch_to_block(block);
        fb.seal_block(block);
        // Empty program body → exit code 0 (a `-> Unit` main carries no value).
        let zero = fb.ins().iconst(types::I64, 0);
        fb.ins().return_(&[zero]);
        fb.finalize();
    }
    module
        .define_function(entry_id, &mut ctx)
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    module.clear_context(&mut ctx);

    module
        .finish()
        .emit()
        .map_err(|e| CodegenError::Backend(e.to_string()))
}
