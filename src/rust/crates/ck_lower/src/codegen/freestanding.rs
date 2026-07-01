//! The **freestanding** `fn main` object emit (FS1 + FS2) — split out of the
//! codegen root so it stays under the file-LoC cap.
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
//!
//! **FS1** handled only the empty body (`fn main() -> Unit {}`). **FS2** adds the
//! first observable freestanding program: a body that is a block of **syscall-leaf
//! calls with literal arguments** (`stdlib.md` §8, FS2). A `Sys::write(1, "…")`
//! lowers to `call ck_syscall(1 /*write nr*/, fd, ptr, len)` — the string
//! literal's bytes go into a **rodata** data object, its address + compile-time
//! byte length are the `(ptr, len)` pair, and `ck_syscall` is an *imported*
//! function the linker resolves from `ck_start.o`. The `syscall` instruction lives
//! only in that trampoline (`stdlib.md` §6.1); codegen emits an ordinary `call`.

use cranelift_codegen::ir::{AbiParam, InstBuilder, Type, Value, types};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
use cranelift_module::{Linkage, Module, default_libcall_names};
use cranelift_object::{ObjectBuilder, ObjectModule};

use ck_hir::ItemRef;

use crate::floor_ir::{self, ExprId, ExprKind, Lit, Resolution, StmtKind};

use super::resolution::{self, SyscallSpec};
use super::{CodegenError, IntrinsicTargets, host_isa_with, read_int};

/// The freestanding program entry (FS1): the symbol the hand-asm `_start` calls,
/// whose `i64` return is forwarded as the process exit code. `Linkage::Export` so
/// `_start` (a separate object) resolves it at link time.
const FREESTANDING_ENTRY_SYMBOL: &str = "ck_entry";

/// The hand-asm syscall trampoline (`crt/ck_start.s`), imported and resolved
/// against `ck_start.o` at link time. `i64 ck_syscall(i64 nr, i64 a1..a6)` — the
/// `SysV` `call` codegen emits; the trampoline shifts the args into the kernel's
/// syscall registers and executes the sole `syscall` instruction (`stdlib.md`
/// §6.1). Declared with exactly the argument count each call passes (nr + the
/// op's args), so `Sys::write` declares a 4-param `(nr, fd, ptr, len)` import.
const SYSCALL_SYMBOL: &str = "ck_syscall";

/// Whether a `-> Unit` `fn main` body lowers on the **freestanding** path: an
/// **empty block** (FS1) or a block whose every statement (and optional tail) is
/// a **call to a syscall-leaf intrinsic with only literal arguments** (FS2).
/// Anything else — a body that needs the `ck_rt` floor (stdout via `StdoutLog`,
/// the arena, records/collections) — routes to the libc + `ck_rt` link instead
/// (`stdlib.md` §8 staging). The driver reads this to pick the `LinkMode`, and
/// [`emit_fn_main_object_freestanding`] emits exactly the shape this accepts.
#[must_use]
pub fn fn_main_is_freestanding(body: &floor_ir::Body, intrinsics: &IntrinsicTargets) -> bool {
    is_freestanding_block(body, intrinsics, body.root())
}

/// Whether the block at `id` is a freestanding body: every statement is an
/// expression statement calling a syscall leaf with literal args, and any tail is
/// the same. An empty block (no statements, no tail) is trivially freestanding —
/// the FS1 bare `fn main` case.
fn is_freestanding_block(body: &floor_ir::Body, intrinsics: &IntrinsicTargets, id: ExprId) -> bool {
    let ExprKind::Block { stmts, tail } = &body.expr(id).kind else {
        return false;
    };
    let stmts_ok = stmts.iter().all(
        |s| matches!(&s.kind, StmtKind::Expr(e) if is_syscall_leaf_call(body, intrinsics, *e)),
    );
    let tail_ok = tail.is_none_or(|t| is_syscall_leaf_call(body, intrinsics, t));
    stmts_ok && tail_ok
}

/// Whether `id` is a call to a registered syscall-leaf intrinsic whose arguments
/// are all literals (FS2's static-literal frame — no params, no concat, no runtime
/// `String` construction, which waits for the arena at FS5).
fn is_syscall_leaf_call(body: &floor_ir::Body, intrinsics: &IntrinsicTargets, id: ExprId) -> bool {
    let ExprKind::Call { callee, args } = &body.expr(id).kind else {
        return false;
    };
    call_syscall_spec(body, intrinsics, *callee).is_some()
        && args.iter().all(|&a| is_literal_arg(body, a))
}

/// Whether an argument expression is a literal FS2 marshals into the syscall: an
/// `Int` (one `i64`) or a `String` (a rodata `(ptr, len)` pair).
fn is_literal_arg(body: &floor_ir::Body, id: ExprId) -> bool {
    matches!(body.expr(id).kind, ExprKind::Lit(Lit::Int | Lit::Str))
}

/// The [`SyscallSpec`] a call's `callee` denotes, if it is a **concrete** call to
/// a registered floor intrinsic (`Resolution::Item(Fn)`, e.g. `Sys::write`) whose
/// `(module, op)` name has a per-OS syscall-table entry. The intrinsic identity
/// comes from the callee fn's registered `(module, op)` name via
/// [`IntrinsicTargets`], never from string-matching the call site.
fn call_syscall_spec(
    body: &floor_ir::Body,
    intrinsics: &IntrinsicTargets,
    callee: ExprId,
) -> Option<SyscallSpec> {
    let ExprKind::Ref(Resolution::Item(ItemRef::Fn(fn_id))) = body.expr(callee).kind else {
        return None;
    };
    let (module, op) = intrinsics.lookup(fn_id)?;
    resolution::syscall_spec(module, op)
}

/// Emit the freestanding object for a `-> Unit` `fn main`: a single exported
/// `ck_entry` function that runs the body's syscall-leaf calls (FS2) — or nothing
/// (FS1's empty body) — then returns `0`, referencing no libc and no `ck_rt`
/// symbol (only the imported `ck_syscall` trampoline, resolved from `ck_start.o`).
///
/// Scope is [`fn_main_is_freestanding`]: an empty block, or a block of
/// syscall-leaf calls with literal arguments. Any other body form is
/// [`CodegenError::Unsupported`] (it stays on the libc + `ck_rt` link, `stdlib.md`
/// §8 staging).
///
/// # Errors
/// [`CodegenError::Unsupported`] if `body` is outside the freestanding frame;
/// [`CodegenError::StrLiteral`] for an unreadable `String` argument;
/// [`CodegenError::Backend`] if Cranelift fails to build the ISA or emit.
pub fn emit_fn_main_object_freestanding(
    body: &floor_ir::Body,
    src: &str,
    intrinsics: &IntrinsicTargets,
) -> Result<Vec<u8>, CodegenError> {
    // Non-PIC (`is_pic = false`): the object is linked `-no-pie -static` into a
    // non-PIE static ELF, so non-PIC code keeps the entry a plain direct call.
    let isa = host_isa_with(false)?;
    let pointer = isa.pointer_type();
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
        emit_freestanding_body(&mut fb, &mut module, src, pointer, intrinsics, body)?;
        // A `-> Unit` main carries no value — exit code 0 (FS1 unchanged).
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

/// Walk the `fn main` block, emitting each statement's (and the tail's)
/// syscall-leaf call for its effect. The block must be freestanding-shaped
/// ([`fn_main_is_freestanding`]); a stray non-syscall statement is a defensive
/// [`CodegenError::Unsupported`] (the driver only routes freestanding bodies here).
fn emit_freestanding_body(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    src: &str,
    pointer: Type,
    intrinsics: &IntrinsicTargets,
    body: &floor_ir::Body,
) -> Result<(), CodegenError> {
    let root = body.expr(body.root());
    let ExprKind::Block { stmts, tail } = &root.kind else {
        return Err(CodegenError::Unsupported(root.span));
    };
    for stmt in stmts {
        match &stmt.kind {
            StmtKind::Expr(e) => emit_syscall_call(fb, module, src, pointer, intrinsics, body, *e)?,
            _ => return Err(CodegenError::Unsupported(stmt.span)),
        }
    }
    if let Some(t) = tail {
        emit_syscall_call(fb, module, src, pointer, intrinsics, body, *t)?;
    }
    Ok(())
}

/// Lower one syscall-leaf call `Sys::write(1, "…")` to `call ck_syscall(nr,
/// a1..)`: resolve the callee's `(module, op)` to its syscall number via the
/// per-OS table, marshal the literal arguments (an `Int` to one `i64`, a `String`
/// to its rodata `(ptr, len)`), then import `ck_syscall` with a signature read off
/// the marshalled values and emit the call (its `i64` result — a byte count or
/// `-errno` — is discarded; FS2 ignores it, `stdlib.md` §6.3).
fn emit_syscall_call(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    src: &str,
    pointer: Type,
    intrinsics: &IntrinsicTargets,
    body: &floor_ir::Body,
    id: ExprId,
) -> Result<(), CodegenError> {
    let node = body.expr(id);
    let ExprKind::Call { callee, args } = &node.kind else {
        return Err(CodegenError::Unsupported(node.span));
    };
    let spec =
        call_syscall_spec(body, intrinsics, *callee).ok_or(CodegenError::Unsupported(node.span))?;

    // The trampoline's first C arg is the syscall number, then the op's args.
    let mut argv: Vec<Value> = vec![fb.ins().iconst(types::I64, spec.nr)];
    for &arg in args {
        emit_literal_arg(fb, module, src, pointer, body, arg, &mut argv)?;
    }

    let mut sig = module.make_signature();
    for &value in &argv {
        sig.params
            .push(AbiParam::new(fb.func.dfg.value_type(value)));
    }
    sig.returns.push(AbiParam::new(types::I64));
    let func_id = module
        .declare_function(SYSCALL_SYMBOL, Linkage::Import, &sig)
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    let func_ref = module.declare_func_in_func(func_id, fb.func);
    fb.ins().call(func_ref, &argv);
    Ok(())
}

/// Marshal one literal syscall argument into the flat value list: an `Int`
/// literal to one `i64`, a `String` literal to its **rodata** `(ptr, len)` pair
/// (the bytes are a read-only data object; `ptr` is its address, `len` a
/// compile-time `iconst` — no runtime construction). Reuses [`super::strings`]'s
/// literal materializer, so the rodata path is identical to the libc `emit_arg`
/// but emits no `ck_rt_alloc`.
fn emit_literal_arg(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    src: &str,
    pointer: Type,
    body: &floor_ir::Body,
    id: ExprId,
    out: &mut Vec<Value>,
) -> Result<(), CodegenError> {
    let node = body.expr(id);
    match &node.kind {
        ExprKind::Lit(Lit::Int) => {
            out.push(fb.ins().iconst(types::I64, read_int(src, node.span)?));
            Ok(())
        }
        ExprKind::Lit(Lit::Str) => {
            let (ptr, len) = super::strings::emit_string(fb, module, src, node.span, pointer)?;
            out.push(ptr);
            out.push(len);
            Ok(())
        }
        _ => Err(CodegenError::Unsupported(node.span)),
    }
}
