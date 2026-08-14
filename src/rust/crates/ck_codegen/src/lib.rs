#![forbid(unsafe_code)]

//! The `Floor IR → Cranelift IR → object` pass — the backend.
//!
//! Since LC2 the Floor IR arrives **block-based and scalar-desugared**: literal
//! values are folded onto `Const` nodes, integer arithmetic / comparisons are
//! primitive `ScalarOp`s, and every `match` is already a decision tree of blocks +
//! `Branch` / `Jump` terminators (the pass owns those decisions — `ck_lower`).
//! This crate's job is the **mechanical** translation ([`emit_cfg_body`],
//! private): Floor block → Cranelift block, `Branch` → `brif`, `Jump` →
//! `jump`, `Const`/`ScalarOp` → `iconst`/`iadd`/…, `Trap` → `trap`, `Return` →
//! the entry wrapper's shape, and the LC3/LC4 memory primitives —
//! `FrameAlloc` → a stack slot, `Alloc` → the one alloc-leaf call ([`leaf`]),
//! `Load`/`Store` at pass-computed offsets, `Offset` → `iadd`/`imul`,
//! `FlatValue` → its component words (`value`, private). `record.rs` died with LC3;
//! `concat.rs` (the flagged anti-pattern: String `+` composed in codegen)
//! died with LC4 — lists, index-reads, and String `+` all desugar in the
//! pass; layout lives in [`ck_lower::layout`]. What remains transitional is
//! the **mock-region residue** (E3–E5: untyped mock bodies addressing
//! codegen-owned global handles — `list`, `mock_state`, `mock_layout`),
//! which retires with mock typing / LC5.
//!
//! **Entry shapes (one link mode since FS8).** Every binary is freestanding:
//! [`freestanding`] emits the no-libc `ck_entry` for a `fn main` program (and,
//! composed by the driver, the CkLang-`Supervisor.ck`-driven actor entry);
//! [`test_object`] the freestanding test binary whose entry is the CkLang
//! `Test::run_one` chain. The pre-FS8 libc emitters (`ck_rt_boot` /
//! `ck_rt_exit_code` / `ck_rt_run_actor` / `ck_rt_run_test`) died with the
//! `ck_rt` crate. The driver ([`ck_driver`]) links the object
//! `-nostdlib -static` against `ck_start.o`. See
//! `docs/impl/lowering/01-cranelift-emit.md`.

use std::collections::HashMap;
use std::fmt;
use std::sync::LazyLock;

use cranelift_codegen::ir::{TrapCode, Type, Value};
use cranelift_codegen::isa::OwnedTargetIsa;
use cranelift_codegen::settings::{self, Configurable};
use cranelift_frontend::FunctionBuilder;
use cranelift_module::FuncId;
use cranelift_object::ObjectModule;

use ck_hir::{FnId, ItemRef, LocalId};
use ck_span::Span;

use ck_lower::floor_ir::{self, ExprId, ExprKind, Resolution};

mod actor;
mod arena;
mod arg;
mod assert;
mod binding;
mod call;
mod cell;
mod cfg;
mod format;
mod frames;
mod freestanding;
mod indirect;
mod leaf;
mod list;
mod mock_layout;
mod mock_state;
mod raise;
mod record_value;
mod resolution;
mod strings;
mod test_object;
pub mod tick;
mod tick_drive;
mod user_fn;
mod value;

pub use actor::ActorBehavior;
pub use frames::{EmittedFrames, EmittedObject};
pub use freestanding::emit_fn_main_object_freestanding;
pub use mock_layout::{ElemField, ElemLayout};
pub use mock_state::{MockField, MockStateInput};
pub use resolution::{
    AssertOps, IntrinsicReshape, IntrinsicTargets, MemTypes, OpDispatch, VariantTags,
};
pub use test_object::{
    FreestandingTestEntry, SharedTestArtifacts, TestFn, TestMock, emit_tests_object_freestanding,
};
pub use user_fn::UserFn;

use mock_state::MockStateCx;

use arg::emit_arg;

/// The Floor CFG → Cranelift walk, re-exported at the crate root because every
/// entry wrapper (`freestanding`, `actor`, `user_fn`, `test_object`) calls it as
/// `super::emit_cfg_body` — the walk moved to a sibling file for the R3 line
/// cap, not to a different place in the crate's vocabulary.
pub(crate) use cfg::{ReturnMode, emit_cfg_body};

/// A per-body map from a resolved body-local ([`LocalId`]) to the Cranelift
/// value list it currently holds. A `String` local is the `(ptr, len)` pair (two
/// values); an `Int` local one `i64`. Populated by parameter binds, `let`
/// statements, and Floor block-param binds (the pass's synthetic locals — a
/// match scrutinee temp, a merge param); read by the `Ref`-to-local paths.
pub(crate) type LocalSlots = HashMap<LocalId, Vec<Value>>;

/// The empty [`MemTypes`] map every body that touches no `Memory` machine-op leaf
/// threads (`'static`, so one instance backs the actor / test / mock-init paths
/// regardless of lifetime). Only the FS4 `fn main` memory path threads a
/// populated map (built by the driver).
static EMPTY_MEM_TYPES: LazyLock<resolution::MemTypes> = LazyLock::new(resolution::MemTypes::new);

/// The empty [`IntrinsicReshape`] every entry / actor / mock / test body threads:
/// none of those paths emits a floor leaf whose body reshapes an operand (the one
/// reshaping leaf, `Floor::address_at`, is only ever called from the arena / alloc
/// user fns, emitted on the [`user_fn`] path). `'static`, so one instance backs
/// them all regardless of lifetime; only the user-fn path threads a populated map.
static EMPTY_RESHAPE: LazyLock<resolution::IntrinsicReshape> =
    LazyLock::new(resolution::IntrinsicReshape::new);

/// The user trap code the impossible exhaustive-match fallthrough carries
/// ([`Terminator::Trap`]). The front-end proved the closed tag set covered
/// (TY7 / E0719), so the block is unreachable; the trap only keeps the CFG
/// well-formed.
const EXHAUSTIVE_FALLTHROUGH: TrapCode = TrapCode::unwrap_user(1);

/// A failure to lower a [`floor_ir::Body`] to a host object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodegenError {
    /// A Floor IR form outside the emitted frame (a transitional node in a
    /// position its module does not handle yet). Carries the offending node's
    /// source span.
    Unsupported(Span),
    /// Cranelift could not build the host ISA or assemble the object module.
    Backend(String),
}

impl fmt::Display for CodegenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported(span) => write!(f, "unsupported Floor IR form at {span:?}"),
            Self::Backend(msg) => write!(f, "cranelift backend error: {msg}"),
        }
    }
}

impl std::error::Error for CodegenError {}

/// The backend optimization level a compile runs Cranelift at — the carrier for
/// the `ckc --opt <none|speed>` flag (owner ruling, 2026-07-18: the level is a
/// compiler flag, not a hardcoded backend value).
///
/// This is a **vendored-backend** setting, NOT a lowering decision: the Floor IR
/// still says `Load`/`Store` at either level, and the let-mut store law's stores
/// survive at `Speed` (verified by the `let_mut` gates' disassembly). `Speed`
/// turns on Cranelift's OWN mid-end (egraph GVN / alias-analysis) + isel quality;
/// `None` emits straight from the Floor IR with that mid-end off.
///
/// [`Speed`](Self::Speed) is the **default**: measured 2026-07-18 on the primes
/// A/B drag-race it is a strict improvement (~7-8% on P-cores) — the `None` path
/// left a 12.9% P-core RMW store-forwarding regression the backend optimizer
/// fixes — with the full workspace suite green at `speed`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum BackendOpt {
    /// No backend optimization: Cranelift's mid-end off (`opt_level = "none"`).
    None,
    /// Cranelift's mid-end + isel quality on (`opt_level = "speed"`) — the
    /// validated default (2026-07-18 primes A/B).
    #[default]
    Speed,
}

impl BackendOpt {
    /// The Cranelift `opt_level` setting string this level maps to — the one
    /// value [`host_isa_with`] writes onto the shared `settings::Flags`.
    fn cranelift_setting(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Speed => "speed",
        }
    }

    /// Parse a `--opt <none|speed>` flag value; `None` for an unrecognized
    /// spelling, which the CLI rejects with usage. The accepted spellings live
    /// with the enum so the flag's grammar and the backend mapping cannot drift.
    #[must_use]
    pub fn from_flag(value: &str) -> Option<Self> {
        match value {
            "none" => Some(Self::None),
            "speed" => Some(Self::Speed),
            _ => None,
        }
    }
}

/// Build the host ISA for the backend at optimization level `opt` (the
/// `ckc --opt` flag, [`BackendOpt`]); `is_pic` chosen by the caller (non-PIC for
/// the freestanding `-no-pie` link, the one production mode since FS8).
///
/// The target ISA feature flags (`has_sse41`, …) are enabled explicitly so
/// Cranelift **inlines** float rounding (`ceil`/`floor`/`trunc`/`nearest` →
/// `roundsd`, which needs SSE4.1) instead of emitting a `call` to a runtime
/// libcall for which there is no floor symbol. This is the primary mitigation
/// from `docs/stdlib.md` §4 item 6 and part of the "no undefined symbols" gate:
/// every real x86-64 CPU and the Alpine container has SSE4.1, so enabling it is
/// safe and keeps the freestanding binary free of Cranelift-synthesized libcall
/// dependencies. Enabling on the *ISA* builder (an ISA feature flag) is distinct
/// from the shared `settings::Flags` (`opt_level`, `is_pic`).
pub(crate) fn host_isa_with(is_pic: bool, opt: BackendOpt) -> Result<OwnedTargetIsa, CodegenError> {
    let mut flags = settings::builder();
    flags
        .set("opt_level", opt.cranelift_setting())
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    flags
        .set("is_pic", if is_pic { "true" } else { "false" })
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    let mut isa_builder =
        cranelift_native::builder().map_err(|e| CodegenError::Backend(e.to_owned()))?;
    isa_builder
        .enable("has_sse41")
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    isa_builder
        .finish(settings::Flags::new(flags))
        .map_err(|e| CodegenError::Backend(e.to_string()))
}

/// The body-side inputs the emit walk threads: the lowered body, its source
/// text, the intrinsic table, the resolution maps, and the host pointer type
/// (also `usize`'s Cranelift type). Grouped so the builder's parameter list
/// stays readable.
#[derive(Clone, Copy)]
pub(crate) struct UnitMainBody<'a> {
    body: &'a floor_ir::Body,
    src: &'a str,
    intrinsics: &'a IntrinsicTargets,
    dispatch: &'a OpDispatch,
    /// The discovered user functions' resolved handles mapped to their emitted
    /// Cranelift ids, so a `Call` to a user fn lowers to `call(FuncId, args)`.
    user_fns: &'a HashMap<FnId, FuncId>,
    /// The ambient `Assert::*` op ids codegen lowers directly (P2.1).
    asserts: AssertOps,
    /// The bare-variant discriminant map (P2.3).
    variants: &'a VariantTags,
    /// The turbofish type-width map (FS4): each `Memory` machine-op call-site's
    /// result-type width, keyed by `(callee span, stamp)`. Empty for a body with
    /// no `Memory` leaf.
    mem_types: &'a MemTypes,
    /// The [`FnId`] of the body being emitted, when it is a user fn (a
    /// monomorphized LC6 stamp included) — the active stamp key
    /// [`MemTypes::lookup`] reads so a stamp reads its own substituted width.
    /// `None` for the freestanding / actor / test / mock entry bodies (never
    /// stamps; their widths are the plain `(span, None)` entries).
    active_fn: Option<FnId>,
    /// The intrinsic-body operand reshape map: for a floor leaf whose
    /// `= intrinsic.<op>(…)` body projects a field off an operand's param
    /// (`Floor::address_at`'s `base.offset`), the per-operand plan the emitter
    /// replays at the call site. Empty (`EMPTY_RESHAPE`) for every body but the
    /// arena / alloc user fns — the only callers of a reshaping leaf.
    reshape: &'a IntrinsicReshape,
    pointer: Type,
    /// The mock-state access for this body (E3): the region a test-fn effect
    /// param names, or the state field an op-body bare sibling ref names. Empty
    /// for every body that touches no mock state.
    mock: &'a MockStateCx,
    /// Where a `Floor::tick` records its site tag + handler; `None` on an entry
    /// shape with no recurrence, where a tick is honest `Unsupported`.
    ticks: Option<&'a tick::TickSites>,
    /// Where this body's `Return`s report an unhandled pending raise (LC10):
    /// a crash sink for the entry wrappers of a may-raise program,
    /// [`raise::CrashSink::None`] everywhere else (bit-identical returns).
    crash: raise::CrashSink,
    /// The FS-test **codegen-tier alloc retarget**: the emitted CkLang
    /// `Arena::alloc`'s Cranelift id, when the freestanding test path armed
    /// it. The codegen-owned allocations (the mock-region residue: region
    /// init, list buffers, `.append` copy-grow — plus a residual `Alloc`
    /// node) call it over the current-arena cell, and the byte copy/compare
    /// lay CFG loops. `None` on a path with no test floor — a codegen-tier
    /// allocation there is an honest error (FS8: no `ck_rt_alloc` fallback).
    alloc_target: Option<FuncId>,
    /// The hidden **return-area pointer** for a `fn` whose by-value return is too
    /// wide for the register file (>`RETURN_REGISTER_BUDGET` words): the
    /// caller-allocated result frame `bind_params` skimmed off the leading block
    /// param, that this body's `ValueWords` `Return` stores its flattened words
    /// through (returning void). `None` for a register / one-word / `Unit`
    /// return and for every non-user-fn wrapper.
    ret_area: Option<Value>,
}

/// Emit one Floor IR expression for its **effect** (its value, if any, is
/// discarded). The frame: an intrinsic / user-fn / assert `Call`, or a
/// mock-state list mutation. Any other form is outside the effect frame.
pub(crate) fn emit_effect(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &mut LocalSlots,
    id: ExprId,
) -> Result<(), CodegenError> {
    let node = inputs.body.expr(id);
    match &node.kind {
        // A call to a discovered **user** function routes to its emitted local
        // Cranelift function; every other call (a concrete provider `fn` or an
        // interface op) bottoms out in a floor intrinsic. One `Call` arm, no
        // special-casing on argument count.
        ExprKind::Call { callee, args } => {
            // Ambient `Assert::*` (soft) is special-cased before dispatch: it
            // carries no provider, so it lowers straight to the floor soft-assert
            // leaf (P2.1) rather than through `OpDispatch`.
            if let Some(result) =
                assert::try_emit(fb, module, inputs, locals, *callee, args, node.span)
            {
                return result;
            }
            // Both a direct user-fn call (`Resolution::Item`) and an interface op
            // the driver dispatched to a *user* fn — a bundled `test { }` mock
            // (E2) — route to the user-call path. An interface op dispatched to a
            // provider intrinsic instead falls through to `emit_intrinsic_call`.
            if let Some(fn_id) = user_fn_callee(inputs, *callee)
                && inputs.user_fns.contains_key(&fn_id)
            {
                return user_fn::emit_user_call(fb, module, inputs, locals, fn_id, (id, args));
            }
            call::emit_intrinsic_call(fb, module, inputs, locals, *callee, args)
        }
        // A folded constant in effect position is a no-op: the LC10 raise
        // desugaring's dead-continuation dummy (`raise_lower`) — nothing to run.
        ExprKind::Const(_) => Ok(()),
        // A mock-state list mutation evaluated for effect (E4): `xs.append(e);`
        // / `xs.clear();` in a mock op or seed body. It yields no value — the
        // Unit-effect frame — so the walk discards its (absent) result.
        ExprKind::ListMutate { .. } => list::emit_list_mutate(fb, module, inputs, locals, id),
        // A memory-primitive store (LC3): a desugared record field init /
        // `with`-override, mechanical (offset computed by the pass).
        ExprKind::Store { .. } => value::emit_store(fb, module, inputs, locals, id),
        // An indirect call evaluated for effect (LC7): the declared result
        // word(s), if any, are discarded — the FS7a behavior-call shape.
        ExprKind::CallIndirect { .. } => {
            indirect::emit_call_indirect_effect(fb, module, inputs, locals, id)
        }
        _ => Err(CodegenError::Unsupported(node.span)),
    }
}

/// The [`FnId`] a `callee` reference denotes as a *user-defined* function, if
/// any: a direct `Resolution::Item(Fn)` names it, and a `Resolution::Op` that
/// the driver's dispatch bound to a fn yields that fn (a bundled `test { }` mock
/// under E2). Returns `None` for a callee that is neither — the caller then only
/// treats it as a user call when the `FnId` is actually one of the emitted user
/// fns (a provider intrinsic dispatch is not, so it falls through to the
/// intrinsic path).
fn user_fn_callee(inputs: &UnitMainBody<'_>, callee: ExprId) -> Option<FnId> {
    match inputs.body.expr(callee).kind {
        ExprKind::Ref(Resolution::Item(ItemRef::Fn(fn_id))) => Some(fn_id),
        ExprKind::Ref(Resolution::Op(op_id)) => inputs.dispatch.lookup(op_id),
        _ => None,
    }
}
