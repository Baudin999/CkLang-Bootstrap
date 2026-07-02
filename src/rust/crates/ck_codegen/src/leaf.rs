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

use cranelift_codegen::ir::{AbiParam, InstBuilder, Type, Value, types};
use cranelift_frontend::FunctionBuilder;
use cranelift_module::{Linkage, Module};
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

/// Import and call the floor's [`ALLOC_SYMBOL`] (`*mut u8 ck_rt_alloc(usize)`),
/// returning the allocated block's pointer. Re-declaring the same import with the
/// same signature is idempotent in the object module (it returns the existing id).
pub(super) fn emit_alloc(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    pointer: Type,
    n: Value,
) -> Result<Value, CodegenError> {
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
