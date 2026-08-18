//! `test fn` binary emission (P2.1 / FS-test) — the codegen half of test
//! execution, freestanding since FS8.
//!
//! Each `test fn` lowers to its own local behavior function (the same effect
//! walk a `fn main` body uses, reused via [`super::ActorBehavior`]); the
//! binary's exported `ck_entry` walks the driver-synthesized entry body —
//! the CkLang `Test::run_one(actor_id, name, FuncAddr(behavior))` per test —
//! which wraps each in the `TestStarted` / `AssertEvaluated` /
//! `TestPassed`|`TestFailed` observation triad inside the lowered CkLang
//! floor, and returns the summed failure count as the suite exit code. (The
//! pre-FS8 libc twin — a `main` looping the floor's `ck_rt_run_test` — died
//! with the `ck_rt` crate.)

use std::collections::HashMap;

use cranelift_codegen::ir::{AbiParam, Type, types};
use cranelift_module::{FuncId, Module, default_libcall_names};
use cranelift_object::{ObjectBuilder, ObjectModule};

use ck_hir::{FnId, LocalId};

use ck_lower::floor_ir;

use super::actor::emit_behavior_fn;
use super::mock_state::{
    MockRegionEmit, MockStateCx, MockStateInput, StateRegion, build_region, op_body_cx,
};
use super::{
    ActorBehavior, AssertOps, BackendOpt, CodegenError, IntrinsicReshape, IntrinsicTargets,
    OpDispatch, UserFn, VariantTags, user_fn,
};

/// One discovered top-level `test fn` ready for codegen: its display name, the
/// lowered Floor IR of its body, that body's source, and the stateful mocked
/// effects it names as parameters. The resolution maps (intrinsics / dispatch /
/// asserts / variants), the user functions, and the mock-state region material
/// are **shared** across every test in the one object ([`SharedTestArtifacts`],
/// P2.6) — a user fn or mock op fn called by several tests is emitted once, not
/// per test — so this per-test struct carries only what actually differs.
pub struct TestFn<'a> {
    /// The test's display name (its `fn` name).
    pub name: &'a str,
    /// The lowered Floor IR of the test's block body.
    pub body: &'a floor_ir::Body,
    /// The body's source text, for recovering literal values from spans.
    pub src: &'a str,
    /// The stateful mocked effects this test names as parameters (E3): each pairs
    /// a shared region `key` with the test's own parameter [`LocalId`] projecting
    /// it (`s.field`). The region's global handle + layout + op code are shared
    /// per effect; this test re-inits the region at its entry and reads it through
    /// `param_local`.
    pub mocks: &'a [TestMock],
}

/// One stateful mocked effect a `test fn` names: the shared region `key` (the
/// effect id) and the test's own parameter [`LocalId`] projecting the region in
/// the test body. Region code + layout are shared per effect (P2.6); only this
/// projecting param is per-test.
pub struct TestMock {
    /// The shared region key (the effect id) — matches a [`MockStateInput::key`].
    pub key: u32,
    /// The `test fn` parameter [`LocalId`] naming this effect (whole-region access
    /// in the test body).
    pub param_local: LocalId,
}

/// The material shared by **every** `test fn` in the one test object (P2.6): the
/// deduped union of user + mock op fns (emitted once), the per-effect mock-state
/// region inputs (declared once, re-init per test), and the resolution maps every
/// body lowers through. Emitting shared code once is what keeps two tests that
/// call the same user fn (`greet`) — or dispatch to the same mock op (`Log::info`)
/// — from emitting a duplicate `ck_user_fn_<id>` / `ck_mock_state_<id>` symbol.
pub struct SharedTestArtifacts<'a> {
    /// The deduped union of every user function reachable from any test body plus
    /// every bundled mock op / `seed fn` (each with a stable [`FnId`]). Declared +
    /// defined once; every test's behavior resolves calls through the one map.
    pub user_fns: &'a [UserFn<'a>],
    /// One [`MockStateInput`] per stateful mocked effect (keyed by effect id): its
    /// region layout, global handle, field initializers, and op/seed fn ids.
    pub mock_states: &'a [MockStateInput<'a>],
    /// Which callee `FnId`s are floor intrinsics and their `(module, op)` names.
    pub intrinsics: &'a IntrinsicTargets,
    /// Compile-time DI for the interface ops the bodies call — one merged dispatch
    /// over all test + user-fn bodies (bindings are consistent across tests).
    pub dispatch: &'a OpDispatch,
    /// The ambient `Assert::*` op ids the bodies call (P2.1).
    pub asserts: AssertOps,
    /// The bare-variant discriminant map (P2.3): each `data` variant's own
    /// `TypeId` to its integer tag.
    pub variants: &'a VariantTags,
    /// The intrinsic-body operand reshape map: `Floor::address_at`'s `base.offset`
    /// projection, replayed when the shared arena / alloc user fns lower.
    pub reshape: &'a IntrinsicReshape,
}

/// Lay out every stateful mocked effect's region **once** for the whole object
/// (P2.6), keyed by effect id: each declares its one per-effect global
/// base-pointer handle (`ck_mock_state_<key>`) and the record-style field layout.
/// Every test that mocks the effect shares this region, re-initializing it at its
/// own (sequential) entry.
fn build_regions(
    module: &mut ObjectModule,
    pointer: Type,
    mock_states: &[MockStateInput<'_>],
) -> Result<HashMap<u32, StateRegion>, CodegenError> {
    let mut regions = HashMap::with_capacity(mock_states.len());
    for input in mock_states {
        regions.insert(input.key, build_region(module, pointer, input)?);
    }
    Ok(regions)
}

/// The op-body field access cx per mock op / seed fn (E3 read + E4 mutate): each
/// of an effect's op fns *and* `seed fn`s reads/mutates that effect's state
/// fields as bare siblings, so each maps to that region's [`op_body_cx`]. Fully
/// owned (clones the `Rc` slot layout). Built once for the shared op-fn emission.
fn build_op_cx(
    mock_states: &[MockStateInput<'_>],
    regions: &HashMap<u32, StateRegion>,
) -> HashMap<FnId, MockStateCx> {
    let mut op_cx = HashMap::new();
    for input in mock_states {
        let Some(region) = regions.get(&input.key) else {
            continue;
        };
        for &fn_id in input.op_fns.iter().chain(&input.seed_fns) {
            op_cx.insert(fn_id, op_body_cx(region));
        }
    }
    op_cx
}

/// Pair each of one test's named stateful mocks with the shared region it
/// projects — cloning the per-effect region handle (cheap) and borrowing that
/// effect's field initializers + seed fns from the shared inputs — into the
/// [`MockRegionEmit`]s the behavior fn consumes (region re-init at test entry +
/// `s.field` projection through `param_local`).
fn test_mock_emits<'a>(
    test_mocks: &[TestMock],
    mock_states: &'a [MockStateInput<'a>],
    regions: &HashMap<u32, StateRegion>,
) -> Vec<MockRegionEmit<'a>> {
    test_mocks
        .iter()
        .filter_map(|tm| {
            let input = mock_states.iter().find(|i| i.key == tm.key)?;
            let region = regions.get(&tm.key)?.clone();
            Some(MockRegionEmit {
                region,
                param_local: tm.param_local,
                fields: &input.fields,
                seed_fns: &input.seed_fns,
            })
        })
        .collect()
}

/// The driver-synthesized **freestanding** test entry (FS-test): the synthetic
/// `ck_entry` Floor body (`Test::run_one` per test, summed failure count), its
/// source (for span-recovered literals), the driver-minted per-test behavior
/// [`FnId`]s the entry's `FuncAddr`s reference (test order), the CkLang
/// `Arena::alloc` the codegen-tier allocations retarget to, and the merged
/// FS4 `Memory` turbofish width map the floor units lower with.
pub struct FreestandingTestEntry<'a> {
    /// The synthetic entry Floor body.
    pub entry: &'a floor_ir::Body,
    /// The entry body's source text.
    pub src: &'a str,
    /// The per-test behavior `FnId`s, in `tests` order.
    pub behaviors: &'a [FnId],
    /// The CkLang `Arena::alloc` (among [`SharedTestArtifacts::user_fns`]),
    /// when the closure ships one — `None` for a suite that never allocates
    /// (the `fn_main` FS5 law: no allocation, no allocator).
    pub alloc: Option<FnId>,
    /// The CkLang `Arena::install` (also among
    /// [`SharedTestArtifacts::user_fns`]), the entry-prologue half of the same
    /// pair — `None` under the same law as [`Self::alloc`]. A suite that
    /// allocates needs BOTH: the retarget below routes an allocation to
    /// `Arena::alloc`, and only `install` writes the header that call reads.
    pub install: Option<FnId>,
    /// The FS4 turbofish width map for the floor units' `Memory` leaves.
    pub mem_types: &'a super::MemTypes,
}

/// Emit the **freestanding** test object (FS-test) — the no-libc/no-`ck_rt`
/// twin of [`emit_tests_object`]: the shared mock regions + user fns emit
/// once for the whole object (with the codegen-tier alloc retarget armed —
/// mock allocations call the CkLang `Arena::alloc` over the current-arena
/// cell, byte copies/compares lay CFG loops), each `test fn` lowers to a
/// behavior fn (mock region init + seeds + body), and the exported `ck_entry`
/// walks the driver-synthesized entry body — `Test::run_one` per test —
/// returning the summed failure count the hand-asm `_start` forwards as the
/// suite exit status.
///
/// # Errors
/// [`CodegenError`] if a body is outside the emitted frame or Cranelift fails.
pub fn emit_tests_object_freestanding(
    tests: &[TestFn<'_>],
    shared: &SharedTestArtifacts<'_>,
    entry: &FreestandingTestEntry<'_>,
    opt: BackendOpt,
) -> Result<super::EmittedObject, CodegenError> {
    // Non-PIC: linked `-no-pie -static` (the FS1 decision).
    let isa = super::host_isa_with(false, opt)?;
    let pointer = isa.pointer_type();
    let object_builder = ObjectBuilder::new(isa, "ck_program", default_libcall_names())
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    let mut module = ObjectModule::new(object_builder);

    let regions = build_regions(&mut module, pointer, shared.mock_states)?;
    let op_cx = build_op_cx(shared.mock_states, &regions);
    // The suite's tick registration sites, filled in as the bodies emit — the
    // SAME collector the `fn main` path uses. An actor started from a `test fn`
    // arms its drive through `Floor::tick` inside its generated `ck_arm`, which
    // lands here as an ordinary user fn; the ONE recurrence in the entry shell
    // then fires it. Before this the test path passed `None` and a tick was
    // honest `Unsupported`, so a `test fn` could start an actor with a receive
    // set but never see it dispatch.
    let sites = super::tick::TickSites::default();
    let (user_ids, frames) = user_fn::emit_user_fns(
        &mut module,
        pointer,
        shared.user_fns,
        (
            shared.intrinsics,
            shared.dispatch,
            shared.asserts,
            shared.variants,
            entry.mem_types,
            shared.reshape,
            Some(&sites),
        ),
        &op_cx,
        entry.alloc,
    )?;
    let alloc_target = resolve_alloc_target(entry.alloc, &user_ids)?;

    // Each test's behavior fn — mock region init + seeds + the body — under
    // its driver-minted FnId, so the entry's `FuncAddr`s resolve.
    let mut entry_ids = user_ids.clone();
    for (index, (test, behavior_fn)) in tests.iter().zip(entry.behaviors).enumerate() {
        let func = emit_one_test_freestanding(
            &mut module,
            pointer,
            (index, test),
            shared,
            (&user_ids, alloc_target),
            &regions,
        )?;
        entry_ids.insert(*behavior_fn, func);
    }

    define_freestanding_entry(
        &mut module,
        pointer,
        shared,
        entry,
        (&entry_ids, alloc_target, &sites),
    )?;
    let bytes = module
        .finish()
        .emit()
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    Ok(super::EmittedObject { bytes, frames })
}

/// Resolve the declared `Arena::alloc` [`FnId`] (if the closure ships one) to
/// its emitted [`FuncId`] — `None` stays `None` (a suite that never allocates
/// has no allocator to target); a declared alloc missing from the emitted user
/// fns is a backend error.
fn resolve_alloc_target(
    alloc: Option<FnId>,
    user_ids: &HashMap<FnId, FuncId>,
) -> Result<Option<FuncId>, CodegenError> {
    alloc
        .map(|fn_id| {
            user_ids.get(&fn_id).copied().ok_or_else(|| {
                CodegenError::Backend(
                    "arena alloc fn was not among the emitted user fns".to_owned(),
                )
            })
        })
        .transpose()
}

/// Lower one `test fn`'s behavior fn — mock region init + seeds + the body,
/// with the codegen-tier alloc retarget armed (every allocation is CkLang). Tests
/// assert and never raise (`mock_testing_model`); a raise that does escape a
/// body propagates through `Test::run_one`'s post-call check to the entry
/// boundary — no per-behavior sink.
fn emit_one_test_freestanding(
    module: &mut ObjectModule,
    pointer: Type,
    test: (usize, &TestFn<'_>),
    shared: &SharedTestArtifacts<'_>,
    ids: (&HashMap<FnId, FuncId>, Option<FuncId>),
    regions: &HashMap<u32, StateRegion>,
) -> Result<FuncId, CodegenError> {
    let (index, test) = test;
    let (user_ids, alloc_target) = ids;
    let behavior = ActorBehavior {
        body: test.body,
        src: test.src,
        intrinsics: shared.intrinsics,
        dispatch: shared.dispatch,
        user_fns: shared.user_fns,
        asserts: shared.asserts,
        variants: shared.variants,
        reshape: shared.reshape,
    };
    let mocks = test_mock_emits(test.mocks, shared.mock_states, regions);
    let symbol = format!("ck_test_behavior_{index}");
    emit_behavior_fn(
        module,
        pointer,
        &behavior,
        user_ids,
        &symbol,
        &mocks,
        super::raise::CrashSink::None,
        alloc_target,
    )
}

/// Define the exported `ck_entry` for the freestanding test binary: walk the
/// driver-synthesized entry body ([`FreestandingTestEntry::entry`]) with the
/// per-test behavior ids resolvable, returning the summed failure count as the
/// `i64` word the hand-asm `_start` forwards. The LC10 boundary check reports
/// an escaped raise on stderr + exit 101 before the normal return.
///
/// The definition itself is [`super::freestanding::define_entry`] — the ONE
/// entry shape. A suite that started no ticking actor gets the byte-identical
/// single `ck_entry` it always had; one that did keeps its body as the local
/// `ck_main_body` and gets the recurrence wrapper, exactly as a `fn main`
/// program does. `main_returns_int = true` because the suite's failure count IS
/// the exit code. The install fn is the SAME FS5 prologue a `fn main` program
/// gets: the codegen-tier retarget (`alloc_target`) decides WHERE an allocation
/// goes — the CkLang `Arena::alloc` — and never that the arena exists. Passing
/// `None` here was that conflation, and it left every allocating `test fn`
/// calling `alloc` over a zero header: `cursor + bytes > capacity` is `0 + n > 0`,
/// so the bump raised `OutOfMemory::Exhausted` and the test reported FAILED
/// (`a_list_literal_in_a_test_fn_body_runs`, which now pins the fix).
fn define_freestanding_entry(
    module: &mut ObjectModule,
    pointer: Type,
    shared: &SharedTestArtifacts<'_>,
    entry: &FreestandingTestEntry<'_>,
    ids: (
        &HashMap<FnId, FuncId>,
        Option<FuncId>,
        &super::tick::TickSites,
    ),
) -> Result<(), CodegenError> {
    let (entry_ids, alloc_target, sites) = ids;
    let mut sig = module.make_signature();
    sig.returns.push(AbiParam::new(types::I64));
    let empty_mock = super::MockStateCx::default();
    let crash = super::raise::program_sink(entry.entry, shared.user_fns);
    let inputs = super::UnitMainBody {
        body: entry.entry,
        src: entry.src,
        intrinsics: shared.intrinsics,
        dispatch: shared.dispatch,
        user_fns: entry_ids,
        asserts: shared.asserts,
        variants: shared.variants,
        mem_types: entry.mem_types,
        // The test entry body is never a stamp (its widths are the plain
        // `(span, None)` entries).
        active_fn: None,
        reshape: shared.reshape,
        pointer,
        mock: &empty_mock,
        // The suite's own registration sites — an actor started from a `test
        // fn` arms its drive here and the ONE recurrence fires it.
        ticks: Some(sites),
        crash,
        alloc_target,
        // The test entry returns the exit code (one word) — never wide by-value.
        ret_area: None,
    };
    // FS5-Arena: an allocating suite installs its arena before the first test,
    // exactly as an allocating program does before its body.
    let install = super::freestanding::resolve_install_id(entry.install, entry_ids)?;
    super::freestanding::define_entry(module, sig, &inputs, (true, install, sites))
}
