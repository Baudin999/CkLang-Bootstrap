//! Gating goldens for the MA1.2 loop desugaring — `while<N>` through LC2
//! Floor-core blocks with a back-edge and the ENFORCED bound guard.
//!
//! Each fixture builds the typed HIR body by hand (the `lowering.rs` style —
//! this drives the pass directly without re-exercising the front-end), lowers
//! it with an ARMED [`ck_lower::LoopFacts`] (the pre-armed unit-test shape the
//! arena facts established), and asserts the CFG: the entry jump materializing
//! the counter param, the per-iteration condition `Branch`, the `i < N` guard
//! over the declared bound, the injected `Call(Bounds::exceeded)` + its
//! `Trap`-terminated dead continuation, and the back-edge `Jump` to an EARLIER
//! block. An UNARMED table errors honestly — an unenforced bound never lowers.

use ck_hir::{BinOp, Body, BodyBuilder, ExprKind, FnId, ItemRef, Lit, Stmt, StmtKind};
use ck_span::{BytePos, FileId, Span};
use ck_types::{Primitive, Ty, TypeckResults};

use ck_lower::floor_ir::{self, ConstVal, IntBinOp, Terminator};
use ck_lower::{
    ArenaFacts, GenericStamps, ListMethods, LoopFacts, LowerError, RaiseFacts, SupervisorFacts,
    TestFacts, VariantFacts, lower_body_full,
};

fn span(start: u32, end: u32) -> Span {
    Span::new(FileId(0), BytePos(start), BytePos(end))
}

fn int() -> Ty {
    Ty::Primitive(Primitive::Int)
}

fn bool_ty() -> Ty {
    Ty::Primitive(Primitive::Bool)
}

/// The `Bounds::exceeded` stand-in the armed table targets.
const EXCEEDED: FnId = FnId(77);

/// Build the typed HIR for `fn spin() -> Int { while<3> 1 < 2 { } 42 }`.
fn while_body() -> (Body, TypeckResults, &'static str) {
    let src = "fn spin() -> Int { while<3> 1 < 2 { } 42 }";
    let mut b = BodyBuilder::new();
    let lhs = b.alloc(ExprKind::Lit(Lit::Int), span(28, 29)); // `1`
    let rhs = b.alloc(ExprKind::Lit(Lit::Int), span(32, 33)); // `2`
    let cmp = b.alloc(
        ExprKind::BinaryOp {
            op: BinOp::Lt,
            lhs,
            rhs,
        },
        span(28, 33),
    );
    let inner = b.alloc(
        ExprKind::Block {
            stmts: vec![],
            tail: None,
        },
        span(34, 37),
    );
    let while_id = b.alloc(
        ExprKind::While {
            bound: Some(3),
            condition: cmp,
            body: inner,
        },
        span(19, 37),
    );
    let tail = b.alloc(ExprKind::Lit(Lit::Int), span(38, 40)); // `42`
    let block = b.alloc(
        ExprKind::Block {
            stmts: vec![Stmt {
                kind: StmtKind::Expr(while_id),
                span: span(19, 37),
            }],
            tail: Some(tail),
        },
        span(17, 42),
    );
    let hir = b.finish(block);
    let mut types = TypeckResults::default();
    types.types.insert(lhs, int());
    types.types.insert(rhs, int());
    types.types.insert(cmp, bool_ty());
    types.types.insert(inner, Ty::Unit);
    types.types.insert(while_id, Ty::Unit);
    types.types.insert(tail, int());
    types.types.insert(block, int());
    (hir, types, src)
}

fn lower(facts: LoopFacts) -> Result<floor_ir::Body, LowerError> {
    let (hir, types, src) = while_body();
    lower_body_full(
        &hir,
        &types,
        src,
        ListMethods::default(),
        &[],
        &VariantFacts::default(),
        &GenericStamps::default(),
        &RaiseFacts::default(),
        ArenaFacts::default(),
        SupervisorFacts::default(),
        TestFacts::default(),
        facts,
    )
}

/// The armed desugaring: back-edged CFG, condition branch, `i < 3` guard,
/// the injected exceeded call, the trapped dead continuation, and the tail
/// `42` returned after the exit.
#[test]
fn while_lowers_to_a_back_edged_cfg_with_the_enforced_guard() {
    let floor = lower(LoopFacts::armed(EXCEEDED)).expect("lowers armed");

    // The projection: every node spanned.
    assert!(floor.iter().all(|e| e.span.start < e.span.end));

    // A back-edge exists: some Jump targets an EARLIER block (the loop head).
    let mut back_edge = false;
    // The guard compare `i < 3` exists (an IntOp Lt against Const 3)…
    let mut guard_const_3 = false;
    // …the injected exceeded call exists…
    let mut exceeded_ref = false;
    // …and its dead continuation Traps.
    let mut trapped = false;
    for (i, block) in floor.blocks().iter().enumerate() {
        match &block.terminator {
            Terminator::Jump { block: target, .. } if (target.0 as usize) < i => back_edge = true,
            Terminator::Trap => trapped = true,
            _ => {}
        }
    }
    for e in floor.iter() {
        match &e.kind {
            floor_ir::ExprKind::IntOp {
                op: IntBinOp::Lt,
                b,
                ..
            } if matches!(
                floor.expr(*b).kind,
                floor_ir::ExprKind::Const(ConstVal::Int(3))
            ) =>
            {
                guard_const_3 = true;
            }
            floor_ir::ExprKind::Ref(floor_ir::Resolution::Item(ItemRef::Fn(f)))
                if *f == EXCEEDED =>
            {
                exceeded_ref = true;
            }
            _ => {}
        }
    }
    assert!(back_edge, "the loop back-edge jumps to an earlier block");
    assert!(
        guard_const_3,
        "the guard compares the counter against N = 3"
    );
    assert!(exceeded_ref, "the exceeded path calls the armed Bounds fn");
    assert!(trapped, "the exceeded call's dead continuation Traps");

    // The loop exit continues into the tail: some block returns Const 42.
    let returns_42 = floor.blocks().iter().any(|b| {
        matches!(
            b.terminator,
            Terminator::Return(Some(v))
                if matches!(floor.expr(v).kind, floor_ir::ExprKind::Const(ConstVal::Int(42)))
        )
    });
    assert!(returns_42, "the block after the loop returns the tail 42");
}

/// UNARMED (no live `Bounds.ck` in the closure): the loop errors honestly —
/// an unenforced declared bound never lowers (it would spin).
#[test]
fn while_without_the_bounds_unit_is_an_honest_error() {
    let err = lower(LoopFacts::default()).expect_err("must not lower unenforced");
    assert!(matches!(err, LowerError::LoopUnsupported(_)), "got {err:?}");
}
