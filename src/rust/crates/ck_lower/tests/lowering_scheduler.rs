//! Gating goldens for the **`MA3c-2b` kernel-cycle special form**
//! (`scheduler_lower`): an armed [`SchedulerFacts`] desugars a
//! `Scheduler::cycle(ctx)` call at the call site into the ONE sanctioned
//! unbounded back-edge — a loop head with NO bound guard whose body is one
//! direct `Call(Scheduler::step, [ctx])` plus the LC10 post-call raise check,
//! branching back to the head while the returned word is nonzero — while the
//! inert default leaves the call an ordinary `Call` (the pre-slice honest
//! shape codegen then rejects).

use ck_hir::{Body, BodyBuilder, ExprKind as HirExprKind, FnId, ItemRef, LocalId, Resolution};
use ck_span::{BytePos, FileId, Span};
use ck_types::TypeckResults;

use ck_lower::floor_ir::{ExprKind, Terminator};
use ck_lower::{
    ArenaFacts, GenericStamps, ListMethods, RaiseFacts, SchedulerFacts, SupervisorFacts,
    VariantFacts, lower_body_full,
};

fn span(start: u32, end: u32) -> Span {
    Span::new(FileId(0), BytePos(start), BytePos(end))
}

/// The wired special-form ids the driver would locate in the live stdlib.
const CYCLE: FnId = FnId(20);
const STEP: FnId = FnId(21);

/// The armed table under test — the located cycle leaf + its step target.
fn armed() -> SchedulerFacts {
    SchedulerFacts::armed(CYCLE, STEP)
}

/// `{ cycle(ctx); }` — a call to the cycle leaf with the ctx handle in
/// `LocalId(0)` (the `run` parameter), the owner shape.
fn cycle_call_hir(arg_count: usize) -> Body {
    let mut b = BodyBuilder::new();
    let callee = b.alloc(
        HirExprKind::Ref(Resolution::Item(ItemRef::Fn(CYCLE))),
        span(2, 7),
    );
    let args = (0..arg_count)
        .map(|_| b.alloc(HirExprKind::Ref(Resolution::Local(LocalId(0))), span(8, 11)))
        .collect();
    let call = b.alloc(HirExprKind::Call { callee, args }, span(2, 12));
    let block = b.alloc(
        HirExprKind::Block {
            stmts: vec![ck_hir::Stmt {
                kind: ck_hir::StmtKind::Expr(call),
                span: span(2, 13),
            }],
            tail: None,
        },
        span(0, 15),
    );
    b.finish(block)
}

fn try_lower(
    hir: &Body,
    facts: SchedulerFacts,
) -> Result<ck_lower::floor_ir::Body, ck_lower::LowerError> {
    lower_body_full(
        hir,
        &TypeckResults::default(),
        "{ cycle(ctx); }",
        ListMethods::default(),
        &[],
        &VariantFacts::default(),
        &ck_lower::layout::RecordLayouts::default(),
        (None, None),
        &GenericStamps::default(),
        &ck_lower::MethodImpls::default(),
        &RaiseFacts::default(),
        ArenaFacts::default(),
        SupervisorFacts::default(),
        ck_lower::TestFacts::default(),
        ck_lower::LoopFacts::default(),
        &ck_lower::StateFacts::default(),
        facts,
    )
}

/// Armed: the cycle desugars to a direct `Call(step)` inside a CFG with a
/// **back-edge Branch** (a `Branch` whose then-target is not a later block —
/// the one loop with no bound guard), and no ordinary call to the leaf
/// survives.
#[test]
fn armed_cycle_desugars_to_a_step_call_with_a_back_edge() {
    let hir = cycle_call_hir(1);

    let floor = try_lower(&hir, armed()).expect("lowers");

    let step_called = floor.iter().any(|e| match &e.kind {
        ExprKind::Call { callee, .. } => matches!(
            floor.expr(*callee).kind,
            ExprKind::Ref(Resolution::Item(ItemRef::Fn(f))) if f == STEP
        ),
        _ => false,
    });
    assert!(
        step_called,
        "the armed cycle's loop body is one direct Call(Scheduler::step)"
    );
    let cycle_survives = floor.iter().any(|e| {
        matches!(
            e.kind,
            ExprKind::Ref(Resolution::Item(ItemRef::Fn(f))) if f == CYCLE
        )
    });
    assert!(
        !cycle_survives,
        "no ordinary reference to the cycle leaf survives the desugaring"
    );
    // The one sanctioned back-edge: some Branch targets a block at-or-before
    // its own position (the loop head), where every other CFG in the pass is
    // forward-only except declared-bound loops.
    let back_edge = floor.blocks().iter().enumerate().any(|(i, blk)| {
        matches!(
            blk.terminator,
            Terminator::Branch { then_block, .. } if (then_block.0 as usize) <= i
        )
    });
    assert!(
        back_edge,
        "the cycle lowers to a Branch back to its loop head (the unbounded back-edge)"
    );
}

/// Inert: the call stays an ordinary `Call` on the leaf (which codegen then
/// rejects honestly — no floor symbol backs `cycle`).
#[test]
fn inert_facts_leave_the_cycle_an_ordinary_call() {
    let hir = cycle_call_hir(1);

    let floor = try_lower(&hir, SchedulerFacts::default()).expect("lowers");

    let ordinary_call = floor.iter().any(|e| match &e.kind {
        ExprKind::Call { callee, .. } => matches!(
            floor.expr(*callee).kind,
            ExprKind::Ref(Resolution::Item(ItemRef::Fn(f))) if f == CYCLE
        ),
        _ => false,
    });
    assert!(
        ordinary_call,
        "an unarmed closure keeps the cycle call ordinary (codegen rejects it)"
    );
}

/// A cycle call outside the leaf's one-arg shape is the defensive
/// `SchedulerShape` error, never a guessed loop.
#[test]
fn a_malformed_cycle_call_reports_the_shape_error() {
    let hir = cycle_call_hir(2);

    let err = try_lower(&hir, armed()).expect_err("two args cannot match cycle(ctx)");

    assert!(
        matches!(err, ck_lower::LowerError::SchedulerShape(_)),
        "the defensive shape error names the leaf, got {err:?}"
    );
}
