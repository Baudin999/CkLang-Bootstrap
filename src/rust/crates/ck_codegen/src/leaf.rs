//! The codegen-tier **allocation + byte-loop leaves** the mock residue
//! composes with, split out of the deleted `concat.rs` (LC4: String `+`
//! desugars in the pass; no concat logic lives in codegen anymore).
//!
//! Since FS8 there is no external leaf here at all: [`emit_alloc`] calls the
//! emitted CkLang `Arena::alloc` over the current-arena cell (the pass's
//! `Alloc` → `Call(Arena::alloc)` seam applied at the codegen tier for the
//! codegen-owned mock-residue allocations), and the byte copy/compare are
//! plain CFG loops ([`emit_byte_copy`] / [`emit_bytes_eq`]). The pre-FS8
//! imports (`ck_rt_alloc`, libc `memcpy`/`memcmp`) died with the libc link.

use cranelift_codegen::ir::condcodes::IntCC;
use cranelift_codegen::ir::{BlockArg, InstBuilder, MemFlagsData, Type, Value, types};
use cranelift_frontend::FunctionBuilder;
use cranelift_module::{FuncId, Module};
use cranelift_object::ObjectModule;

use ck_lower::arena_cell;

use super::CodegenError;

/// Emit one arena allocation of `n` bytes, returning the block's pointer:
/// call the emitted CkLang `Arena::alloc(arena, n)` over the current-arena
/// cell. `Arena::alloc(arena: Region, bytes: usize)` takes its `Region`
/// argument **flattened** (FC-a — `offset` then `size`, the two words
/// `Arena::install` stored into the cell), so this passes both cell words plus
/// `n`, matching the callee's `(offset, size, bytes)` signature. The LC10
/// post-call raise check is NOT emitted here: a mock-region OOM leaves the raise
/// cell pending and surfaces at the entry boundary's crash check — stated
/// honestly.
///
/// An unarmed `alloc_target` (`None`) is an honest [`CodegenError`]: since
/// FS8 there is no `ck_rt_alloc` to fall back to — a codegen-tier allocation
/// outside an armed path (the test floor) has no lowering target.
pub(super) fn emit_alloc(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    pointer: Type,
    alloc_target: Option<FuncId>,
    n: Value,
) -> Result<Value, CodegenError> {
    let Some(alloc) = alloc_target else {
        return Err(CodegenError::Backend(
            "allocation with no CkLang `Arena::alloc` target — the closure must ship the live              stdlib's arena floor (the `ck_rt_alloc` fallback died at FS8)"
                .to_owned(),
        ));
    };
    let cell = super::cell::cell_addr(fb, module, pointer, arena_cell::SYMBOL, arena_cell::SIZE)?;
    // The cell holds the arena `Region` as its two flattened words — `offset` at
    // 0, `size` at one word — exactly what `Arena::alloc`'s flattened `Region`
    // parameter expects (`Arena::install` wrote both).
    let offset = fb.ins().load(pointer, MemFlagsData::trusted(), cell, 0);
    let size = fb.ins().load(
        pointer,
        MemFlagsData::trusted(),
        cell,
        pointer.bytes().cast_signed(),
    );
    let alloc_ref = module.declare_func_in_func(alloc, fb.func);
    let alloc_call = fb.ins().call(alloc_ref, &[offset, size, n]);
    Ok(fb.inst_results(alloc_call)[0])
}

/// A **CFG byte-copy loop** — the freestanding replacement for the libc
/// `memcpy` import (FS-test): `for i in 0..n { dst[i] = src[i] }`, the same
/// three-block loop shape the pass's LC4 `byte_copy_loop` lays, emitted at the
/// Cranelift tier because the mock-residue copy is codegen-owned. A zero `n`
/// skips the body entirely.
pub(super) fn emit_byte_copy(
    fb: &mut FunctionBuilder,
    pointer: Type,
    parts: (Value, Value, Value),
) {
    let (dst, src, n) = parts;
    let head = fb.create_block();
    let body = fb.create_block();
    let exit = fb.create_block();
    fb.append_block_param(head, pointer);

    let zero = fb.ins().iconst(pointer, 0);
    fb.ins().jump(head, &[BlockArg::Value(zero)]);

    fb.switch_to_block(head);
    let i = fb.block_params(head)[0];
    let more = fb.ins().icmp(IntCC::SignedLessThan, i, n);
    fb.ins().brif(more, body, &[], exit, &[]);

    fb.switch_to_block(body);
    fb.seal_block(body);
    let src_addr = fb.ins().iadd(src, i);
    let byte = fb
        .ins()
        .load(types::I8, MemFlagsData::trusted(), src_addr, 0);
    let dst_addr = fb.ins().iadd(dst, i);
    fb.ins().store(MemFlagsData::trusted(), byte, dst_addr, 0);
    let one = fb.ins().iconst(pointer, 1);
    let next = fb.ins().iadd(i, one);
    fb.ins().jump(head, &[BlockArg::Value(next)]);
    fb.seal_block(head);

    fb.switch_to_block(exit);
    fb.seal_block(exit);
}

/// A **CFG byte-compare loop** — the freestanding replacement for the libc
/// `memcmp` import (FS-test): walk `n` bytes of `a` and `b`, yielding an `i8`
/// `1` iff every byte matches (`0` on the first mismatch). The caller has
/// already equal-checked the lengths, so only same-length blocks reach here;
/// a zero `n` yields equal without reading either pointer.
pub(super) fn emit_bytes_eq(
    fb: &mut FunctionBuilder,
    pointer: Type,
    parts: (Value, Value, Value),
) -> Value {
    let (a, b, n) = parts;
    let head = fb.create_block();
    let body = fb.create_block();
    let exit = fb.create_block();
    fb.append_block_param(head, pointer);
    fb.append_block_param(exit, types::I8);

    let zero = fb.ins().iconst(pointer, 0);
    fb.ins().jump(head, &[BlockArg::Value(zero)]);

    fb.switch_to_block(head);
    let i = fb.block_params(head)[0];
    let more = fb.ins().icmp(IntCC::SignedLessThan, i, n);
    let equal = fb.ins().iconst(types::I8, 1);
    fb.ins()
        .brif(more, body, &[], exit, &[BlockArg::Value(equal)]);

    fb.switch_to_block(body);
    fb.seal_block(body);
    let a_addr = fb.ins().iadd(a, i);
    let a_byte = fb.ins().load(types::I8, MemFlagsData::trusted(), a_addr, 0);
    let b_addr = fb.ins().iadd(b, i);
    let b_byte = fb.ins().load(types::I8, MemFlagsData::trusted(), b_addr, 0);
    let byte_eq = fb.ins().icmp(IntCC::Equal, a_byte, b_byte);
    let one = fb.ins().iconst(pointer, 1);
    let next = fb.ins().iadd(i, one);
    let unequal = fb.ins().iconst(types::I8, 0);
    fb.ins().brif(
        byte_eq,
        head,
        &[BlockArg::Value(next)],
        exit,
        &[BlockArg::Value(unequal)],
    );
    fb.seal_block(head);

    fb.switch_to_block(exit);
    fb.seal_block(exit);
    fb.block_params(exit)[0]
}
