//! The **freestanding** `fn main` object emit (FS1 + FS2 + FS3) — split out of
//! the codegen root so it stays under the file-LoC cap.
//!
//! Emits the single exported `ck_entry` — the whole program in a
//! no-libc/no-std binary (`docs/stdlib.md` §7); since FS8 this is the ONLY `fn
//! main` entry emit (the libc twin died with the `ck_rt` crate). The hand-asm `_start` in
//! the linked crt (`crt/ck_start.s`) calls `ck_entry` and forwards its `i64`
//! return as the `exit_group` status; the object is linked
//! `cc -nostdlib -static -no-pie <obj> ck_start.o`
//! (`ck_driver::link::link_executable_freestanding_at`), yielding an ELF with an
//! empty `NEEDED` and no undefined symbols.
//!
//! The entry wrapper is thin: everything below it — user-fn emission
//! ([`super::user_fn::emit_user_fns`]), the effect-dispatch walk
//! ([`super::emit_effect`]), argument/string materialization, and the
//! syscall-leaf emit — is the shared machinery every entry shape walks.

use std::collections::HashMap;

use cranelift_codegen::ir::{AbiParam, InstBuilder, types};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
use cranelift_module::{Linkage, Module, default_libcall_names};
use cranelift_object::{ObjectBuilder, ObjectModule};

use ck_lower::floor_ir;

use super::{
    AssertOps, BackendOpt, CodegenError, IntrinsicReshape, IntrinsicTargets, LocalSlots, MemTypes,
    MockStateCx, OpDispatch, ReturnMode, UnitMainBody, UserFn, VariantTags, host_isa_with, tick,
};

/// The freestanding program entry (FS1): the symbol the hand-asm `_start` calls,
/// whose `i64` return is forwarded as the process exit code. `Linkage::Export` so
/// `_start` (a separate object) resolves it at link time.
pub(super) const FREESTANDING_ENTRY_SYMBOL: &str = "ck_entry";

/// Where the user's `fn main` body lands when the program registered a tick and
/// `ck_entry` therefore becomes the wrapper that drives the recurrence around
/// it. `Linkage::Local` — nothing outside the object names it. A program with
/// no tick never declares this symbol and keeps `fn main` AS `ck_entry`.
const MAIN_BODY_SYMBOL: &str = "ck_main_body";

/// Emit the freestanding object for a `-> Unit` `fn main`: the reachable user
/// functions (the dispatched CkLang providers, e.g. `StdoutLog::info`) via the
/// SHARED [`super::user_fn::emit_user_fns`], then a single exported `ck_entry`
/// whose body is the SHARED effect walk ([`super::emit_effect`]) over `body`,
/// returning `0`. It references no libc and no runtime symbol — only the
/// imported `ck_syscall` trampoline (emitted by the shared syscall-leaf path,
/// resolved from `ck_start.o`). A body reaching a leaf with no freestanding
/// lowering fails codegen honestly (there is no other link mode, FS8).
///
/// # Errors
/// [`CodegenError::Unsupported`] for a body form outside the shared emit frame;
/// [`CodegenError::Backend`] if Cranelift fails to build the ISA or emit.
#[allow(clippy::too_many_arguments)] // FS4/FS5: the entry emit's inputs are irreducible — the body, its source, the four codegen maps, the turbofish widths, the intrinsic-body operand reshape map, whether `main` returns an `Int` value, the FS5 arena-install fn, and the `--opt` backend level.
pub fn emit_fn_main_object_freestanding(
    body: &floor_ir::Body,
    src: &str,
    intrinsics: &IntrinsicTargets,
    dispatch: &OpDispatch,
    user_fns: &[UserFn<'_>],
    asserts: AssertOps,
    variants: &VariantTags,
    mem_types: &MemTypes,
    reshape: &IntrinsicReshape,
    main_returns_int: bool,
    arena_install: Option<ck_hir::FnId>,
    opt: BackendOpt,
) -> Result<super::EmittedObject, CodegenError> {
    let (mut module, pointer) = new_program_module(opt)?;

    // The program's tick registration sites, filled in as the bodies emit —
    // a `Floor::tick` may sit in any user fn as well as in `fn main`, so the
    // collector is shared by both emits and read once, after.
    let sites = tick::TickSites::default();
    let maps = (
        intrinsics,
        dispatch,
        asserts,
        variants,
        mem_types,
        reshape,
        Some(&sites),
    );
    let (user_ids, frames) = emit_program_user_fns(&mut module, pointer, user_fns, maps)?;

    let mut sig = module.make_signature();
    sig.returns.push(AbiParam::new(types::I64));

    let empty_mock = MockStateCx::default();
    // LC10: a may-raise freestanding `fn main` reports an unhandled raise on
    // stderr and exits `CRASH_EXIT`; a raise-free program keeps `None`.
    let crash =
        super::raise::program_sink(super::raise::CrashSink::FreestandingMain, body, user_fns);
    let inputs = UnitMainBody {
        body,
        src,
        intrinsics,
        dispatch,
        user_fns: &user_ids,
        asserts,
        variants,
        mem_types,
        active_fn: None, // entry body — never a stamp, reads plain `(span, None)` widths
        // A `fn main` may call a reshaping leaf over its own region — real reshape.
        reshape,
        pointer,
        mock: &empty_mock,
        ticks: Some(&sites),
        crash,
        alloc_target: None, // the codegen-tier retarget is the test path's (FS-test)
        ret_area: None,     // the entry returns the `Int` exit code / void, never wide
    };
    // FS5-Arena: an allocating program installs its arena before the body.
    let install = resolve_install_id(arena_install, &user_ids)?;
    define_entry(
        &mut module,
        sig,
        &inputs,
        (main_returns_int, install, &sites),
    )?;

    let emitted = module.finish().emit();
    let bytes = emitted.map_err(|e| CodegenError::Backend(e.to_string()))?;
    Ok(super::EmittedObject { bytes, frames })
}

/// Emit the dispatched CkLang provider fns (and their transitive callees)
/// through the SHARED user-fn emitter — empty for a body with no providers.
/// Split out of [`emit_fn_main_object_freestanding`] so that function stays
/// under the R4 per-function line cap.
fn emit_program_user_fns(
    module: &mut ObjectModule,
    pointer: cranelift_codegen::ir::Type,
    user_fns: &[UserFn<'_>],
    maps: super::user_fn::BodyMaps<'_>,
) -> Result<
    (
        HashMap<ck_hir::FnId, cranelift_module::FuncId>,
        super::EmittedFrames,
    ),
    CodegenError,
> {
    super::user_fn::emit_user_fns(
        module,
        pointer,
        user_fns,
        maps,
        &HashMap::new(),
        None, // the `fn main` path retargets allocations in the PASS (FS5-Arena)
    )
}

/// Build the non-PIC `ObjectModule` + host pointer type for a freestanding emit:
/// `is_pic = false`, since the object is linked `-no-pie -static` into a non-PIE
/// static ELF, so non-PIC code keeps the entry a plain direct call.
fn new_program_module(
    opt: BackendOpt,
) -> Result<(ObjectModule, cranelift_codegen::ir::Type), CodegenError> {
    let isa = host_isa_with(false, opt)?;
    let pointer = isa.pointer_type();
    let object_builder = ObjectBuilder::new(isa, "ck_program", default_libcall_names())
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    Ok((ObjectModule::new(object_builder), pointer))
}

/// Resolve the FS5 arena-install fn's resolved [`ck_hir::FnId`] against the
/// emitted user fns' Cranelift ids: the driver lowered `Arena::install` as an
/// ordinary user fn, so its absence here is a backend invariant break.
fn resolve_install_id(
    arena_install: Option<ck_hir::FnId>,
    user_ids: &HashMap<ck_hir::FnId, cranelift_module::FuncId>,
) -> Result<Option<cranelift_module::FuncId>, CodegenError> {
    arena_install
        .map(|fn_id| {
            user_ids.get(&fn_id).copied().ok_or_else(|| {
                CodegenError::Backend(
                    "arena install fn was not among the emitted user fns".to_owned(),
                )
            })
        })
        .transpose()
}

/// Define the program entry.
///
/// The user's `fn main` body is built FIRST, because emitting it is what
/// discovers the tick registration sites. A program that registered none is
/// finished right there: its body IS `ck_entry`, byte-for-byte the function
/// this file emitted before the grain existed. A program that did register one
/// keeps its body as a private `ck_main_body` and gets an exported `ck_entry`
/// that calls it, runs the ONE recurrence, and returns the program's last value.
/// **Both entry shapes come through here** (test-fn tick-drain): the `ckc test`
/// entry ([`super::test_object`]) is the same shape with `main_returns_int =
/// true` (its body value is the suite's failure count, the exit code) and no
/// arena-install prologue (the test path retargets allocations in the codegen
/// tier instead, through `UnitMainBody::alloc_target`). A test binary is not a
/// special binary: an actor started from a `test fn` registers its tick in the
/// same `TickSites`, and the ONE recurrence drains it here — never a second,
/// test-only drive.
pub(super) fn define_entry(
    module: &mut ObjectModule,
    sig: cranelift_codegen::ir::Signature,
    inputs: &UnitMainBody<'_>,
    plan: (bool, Option<cranelift_module::FuncId>, &tick::TickSites),
) -> Result<(), CodegenError> {
    let (main_returns_int, install, sites) = plan;
    let mut ctx = build_body(module, sig.clone(), inputs, (main_returns_int, install))?;
    let handlers = sites.handlers();
    let symbol = if handlers.is_empty() {
        (FREESTANDING_ENTRY_SYMBOL, Linkage::Export)
    } else {
        (MAIN_BODY_SYMBOL, Linkage::Local)
    };
    let body_id = declare(module, symbol.0, symbol.1, &sig)?;
    module
        .define_function(body_id, &mut ctx)
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    module.clear_context(&mut ctx);
    if handlers.is_empty() {
        return Ok(());
    }
    let entry_id = declare(module, FREESTANDING_ENTRY_SYMBOL, Linkage::Export, &sig)?;
    define_tick_entry(module, sig, (entry_id, body_id), (inputs, &handlers))
}

/// Declare one entry-shell function.
fn declare(
    module: &mut ObjectModule,
    symbol: &str,
    linkage: Linkage,
    sig: &cranelift_codegen::ir::Signature,
) -> Result<cranelift_module::FuncId, CodegenError> {
    module
        .declare_function(symbol, linkage, sig)
        .map_err(|e| CodegenError::Backend(e.to_string()))
}

/// Build the `fn main` body function: create its entry block, emit the FS5
/// arena-install prologue when the program allocates (`install`), and emit its
/// terminator over `inputs` — `fn main` takes no parameters, so its local slot
/// map starts empty (`let` bindings populate it, R2a). Split out of
/// [`define_entry`] so that function stays under the R4 per-function line cap.
fn build_body(
    module: &mut ObjectModule,
    sig: cranelift_codegen::ir::Signature,
    inputs: &UnitMainBody<'_>,
    plan: (bool, Option<cranelift_module::FuncId>),
) -> Result<cranelift_codegen::Context, CodegenError> {
    let (main_returns_int, install) = plan;
    let mut ctx = module.make_context();
    ctx.func.signature = sig;
    let mut fb_ctx = FunctionBuilderContext::new();
    {
        let mut fb = FunctionBuilder::new(&mut ctx.func, &mut fb_ctx);
        let block = fb.create_block();
        fb.switch_to_block(block);
        fb.seal_block(block);
        // FS5-Arena: install the arena BEFORE the body — every retargeted
        // `Arena::alloc` call reads the cell this prologue writes.
        if let Some(install_id) = install {
            super::arena::emit_arena_install(&mut fb, module, inputs.pointer, install_id)?;
        }
        let mut locals = LocalSlots::new();
        // A `-> Int` main (FS4) returns its body's tail value — the hand-asm
        // `_start` forwards `ck_entry`'s return as the `exit_group` status. A
        // `-> Unit` main runs its tail for effect and returns `0` (FS1).
        let mode = if main_returns_int {
            ReturnMode::ValueWord
        } else {
            ReturnMode::UnitZeroWord
        };
        super::emit_cfg_body(&mut fb, module, inputs, &mut locals, mode)?;
        fb.finalize();
    }
    Ok(ctx)
}

/// Define the `ck_entry` of a program that registered a tick: run `fn main`,
/// then the ONE recurrence, then return.
///
/// A may-raise program checks the LC10 raise cell in between. `fn main`'s own
/// crash path already wrote the report to stderr and returned `CRASH_EXIT`, so
/// a crashed program must not go on to drive: it returns that code. The
/// `defer`-based tick lifecycle law clears a registration on the crash exit
/// too, so for well-formed source this check is belt and braces — but a source
/// that skipped the `defer` would otherwise fire ticks after its own death.
///
/// This is the check BEFORE the drive; the drive carries a second one INSIDE
/// it, after every dispatch ([`super::tick_drive::emit_settle`]), because a
/// handler raise is raised after `fn main` has already returned cleanly. Same
/// emit, same cell, two boundaries.
fn define_tick_entry(
    module: &mut ObjectModule,
    sig: cranelift_codegen::ir::Signature,
    ids: (cranelift_module::FuncId, cranelift_module::FuncId),
    program: (&UnitMainBody<'_>, &[cranelift_module::FuncId]),
) -> Result<(), CodegenError> {
    let (entry_id, body_id) = ids;
    let (inputs, handlers) = program;
    let mut ctx = module.make_context();
    ctx.func.signature = sig;
    let mut fb_ctx = FunctionBuilderContext::new();
    {
        let mut fb = FunctionBuilder::new(&mut ctx.func, &mut fb_ctx);
        let block = fb.create_block();
        fb.switch_to_block(block);
        fb.seal_block(block);
        let callee = module.declare_func_in_func(body_id, fb.func);
        let call = fb.ins().call(callee, &[]);
        let code = fb.inst_results(call)[0];
        if let Some(tag) = super::raise::emit_pending_tag(&mut fb, module, inputs)? {
            let crashed = fb.create_block();
            let live = fb.create_block();
            fb.ins().brif(tag, crashed, &[], live, &[]);
            fb.switch_to_block(crashed);
            fb.ins().return_(&[code]);
            fb.switch_to_block(live);
        }
        let last = super::tick_drive::emit_drive(
            &mut fb,
            module,
            inputs.pointer,
            (handlers, inputs.crash),
            code,
        )?;
        fb.ins().return_(&[last]);
        fb.seal_all_blocks();
        fb.finalize();
    }
    module
        .define_function(entry_id, &mut ctx)
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    module.clear_context(&mut ctx);
    Ok(())
}
