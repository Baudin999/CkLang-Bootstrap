//! The imported **floor-leaf calls** — the three external symbols the
//! transitional tier still composes with, split out of the deleted
//! `concat.rs` (LC4: String `+` desugars in the pass; no concat logic lives
//! in codegen anymore).
//!
//! - [`emit_alloc`] — the interim host allocator (`ck_rt_alloc`). Called by
//!   the mechanical [`ExprKind::Alloc`](ck_lower::floor_ir::ExprKind::Alloc)
//!   emit (the pass's arena-allocation decision, LC4) and by the transitional
//!   mock tier (region init, list-buffer build, `.append` copy-grow). Dies at
//!   FS5-Arena, when the leaf becomes the CkLang `Arena::alloc`.
//! - [`emit_memcpy`] — libc `memcpy`, now used **only** by the mock-region
//!   `.append` copy-grow (E4, libc-linked test binaries). The pass's own copy
//!   is a Floor-core byte loop, not this import.
//! - [`emit_memcmp`] — libc `memcmp`, the byte-compare leaf the codegen-side
//!   `String` `==` (the assert tier, P2.5) still composes with a length check.

use cranelift_codegen::ir::condcodes::IntCC;
use cranelift_codegen::ir::{AbiParam, BlockArg, InstBuilder, MemFlags, Type, Value, types};
use cranelift_frontend::FunctionBuilder;
use cranelift_module::{FuncId, Linkage, Module};
use cranelift_object::ObjectModule;

use super::CodegenError;

/// The floor's interim host-allocator leaf (`ck_rt::entry::ck_rt_alloc`), imported
/// and resolved against `libck_rt.a` at link time. `*mut u8 ck_rt_alloc(usize)`.
const ALLOC_SYMBOL: &str = "ck_rt_alloc";

/// The C library's `memcpy`, available because the driver links the program
/// against a static libc (`cc -static`). `void *memcpy(void *dst, const void
/// *src, size_t n)` — the copy leaf the mock `.append` copy-grow composes with
/// the allocator.
const MEMCPY_SYMBOL: &str = "memcpy";

/// The C library's `memcmp`, available the same way as [`MEMCPY_SYMBOL`] (static
/// libc). `int memcmp(const void *a, const void *b, size_t n)` — the byte-compare
/// leaf `String` equality (P2.5) composes with a length check. Returns `0` iff the
/// first `n` bytes are equal; `n == 0` returns `0` without reading either pointer.
const MEMCMP_SYMBOL: &str = "memcmp";

/// Emit one arena allocation of `n` bytes, returning the block's pointer.
///
/// **Armed** (`alloc_target` — the FS-test freestanding path): call the
/// emitted CkLang `Arena::alloc(base, n)` over the current-arena cell — the
/// pass's `Alloc` → `Call(Arena::alloc)` seam, applied at the codegen tier
/// for the codegen-owned mock-residue allocations. The LC10 post-call raise
/// check is NOT emitted here: a mock-region OOM leaves the raise cell pending
/// and surfaces at the entry boundary's crash check — stated honestly.
///
/// **Unarmed** (every libc path): import and call the floor's [`ALLOC_SYMBOL`]
/// (`*mut u8 ck_rt_alloc(usize)`), bit-identically. Re-declaring the same
/// import with the same signature is idempotent in the object module.
pub(super) fn emit_alloc(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    pointer: Type,
    alloc_target: Option<FuncId>,
    n: Value,
) -> Result<Value, CodegenError> {
    if let Some(alloc) = alloc_target {
        let cell = super::arena::arena_cell_addr(fb, module, pointer)?;
        let base = fb.ins().load(pointer, MemFlags::trusted(), cell, 0);
        let alloc_ref = module.declare_func_in_func(alloc, fb.func);
        let alloc_call = fb.ins().call(alloc_ref, &[base, n]);
        return Ok(fb.inst_results(alloc_call)[0]);
    }
    let mut sig = module.make_signature();
    sig.params.push(AbiParam::new(pointer));
    sig.returns.push(AbiParam::new(pointer));
    let func_id = module
        .declare_function(ALLOC_SYMBOL, Linkage::Import, &sig)
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    let func_ref = module.declare_func_in_func(func_id, fb.func);
    let call = fb.ins().call(func_ref, &[n]);
    Ok(fb.inst_results(call)[0])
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
    let byte = fb.ins().load(types::I8, MemFlags::trusted(), src_addr, 0);
    let dst_addr = fb.ins().iadd(dst, i);
    fb.ins().store(MemFlags::trusted(), byte, dst_addr, 0);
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
    let a_byte = fb.ins().load(types::I8, MemFlags::trusted(), a_addr, 0);
    let b_addr = fb.ins().iadd(b, i);
    let b_byte = fb.ins().load(types::I8, MemFlags::trusted(), b_addr, 0);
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

/// Import and call libc's [`MEMCPY_SYMBOL`] (`void *memcpy(void *dst, const void
/// *src, size_t n)`) to copy `n` bytes from `src` to `dst`. `parts` is
/// `(dst, src, n)`; the returned `dst` is discarded (the caller already holds it).
/// Only the mock-region `.append` copy-grow (E4, `super::list`) still calls this;
/// a `n == 0` copy is a safe no-op (an append from an empty list copies nothing).
pub(super) fn emit_memcpy(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    pointer: Type,
    parts: (Value, Value, Value),
) -> Result<(), CodegenError> {
    let (dst, src, n) = parts;
    let mut sig = module.make_signature();
    sig.params.push(AbiParam::new(pointer));
    sig.params.push(AbiParam::new(pointer));
    sig.params.push(AbiParam::new(pointer));
    sig.returns.push(AbiParam::new(pointer));
    let func_id = module
        .declare_function(MEMCPY_SYMBOL, Linkage::Import, &sig)
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    let func_ref = module.declare_func_in_func(func_id, fb.func);
    fb.ins().call(func_ref, &[dst, src, n]);
    Ok(())
}

/// Import and call libc's [`MEMCMP_SYMBOL`] (`int memcmp(const void *a, const
/// void *b, size_t n)`) to byte-compare `n` bytes of `a` and `b`, returning the
/// C `int` result (`i32`, zero iff equal) — the byte-compare leaf `String`
/// equality composes with a length check. `parts` is `(a, b, n)`; the caller must
/// only invoke this with `n` bytes known present in both blocks (guard `n == 0`
/// and differing lengths upstream). Idempotent import, like [`emit_alloc`].
pub(super) fn emit_memcmp(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    pointer: Type,
    parts: (Value, Value, Value),
) -> Result<Value, CodegenError> {
    let (a, b, n) = parts;
    let mut sig = module.make_signature();
    sig.params.push(AbiParam::new(pointer));
    sig.params.push(AbiParam::new(pointer));
    sig.params.push(AbiParam::new(pointer));
    sig.returns.push(AbiParam::new(types::I32));
    let func_id = module
        .declare_function(MEMCMP_SYMBOL, Linkage::Import, &sig)
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    let func_ref = module.declare_func_in_func(func_id, fb.func);
    let call = fb.ins().call(func_ref, &[a, b, n]);
    Ok(fb.inst_results(call)[0])
}
