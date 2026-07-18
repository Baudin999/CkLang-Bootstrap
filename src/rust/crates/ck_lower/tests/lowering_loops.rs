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
use ck_types::{Ty, TypeckResults};

use ck_lower::floor_ir::{self, ConstVal, ScalarBinOp, Terminator};
use ck_lower::{
    ArenaFacts, GenericStamps, ListMethods, LoopFacts, LowerError, RaiseFacts, SupervisorFacts,
    TestFacts, VariantFacts, lower_body_full,
};

fn span(start: u32, end: u32) -> Span {
    Span::new(FileId(0), BytePos(start), BytePos(end))
}

/// A fabricated leaf world for the fixtures: `Int` (the {64, signed, int}
/// word) and `Bool` (the 8-bit unsigned truth word) as registered leaf ids,
/// installed on every `TypeckResults` the tests hand the pass — the fixture
/// twin of the driver-settled snapshot.
const INT_LEAF: ck_hir::TypeId = ck_hir::TypeId(9001);
const BOOL_LEAF: ck_hir::TypeId = ck_hir::TypeId(9002);

fn test_leafs() -> ck_hir::LeafReprs {
    let mut l = ck_hir::LeafReprs::default();
    l.insert(INT_LEAF, ck_hir::LeafRepr::word_int());
    l.insert(BOOL_LEAF, ck_hir::LeafRepr::unsigned_word(8));
    l.set_well_known(Some(BOOL_LEAF), Some(INT_LEAF));
    l
}

fn int() -> Ty {
    Ty::nominal(INT_LEAF, vec![])
}

fn bool_ty() -> Ty {
    Ty::nominal(BOOL_LEAF, vec![])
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
    let mut types = TypeckResults {
        leaf_reprs: test_leafs(),
        ..TypeckResults::default()
    };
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
        &ck_lower::layout::RecordLayouts::default(),
        (None, None),
        &GenericStamps::default(),
        &ck_lower::MethodImpls::default(),
        &RaiseFacts::default(),
        ArenaFacts::default(),
        SupervisorFacts::default(),
        TestFacts::default(),
        facts,
        &ck_lower::StateFacts::default(),
        ck_lower::SchedulerFacts::default(),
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
    // The guard compare `i < 3` exists (an ScalarOp Lt against Const 3)…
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
            floor_ir::ExprKind::ScalarOp {
                op: ScalarBinOp::Lt,
                b,
                ..
            } if matches!(
                floor.expr(*b).kind,
                floor_ir::ExprKind::Const(ConstVal::Int { bits: 3, .. })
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
                if matches!(floor.expr(v).kind, floor_ir::ExprKind::Const(ConstVal::Int { bits: 42, .. }))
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

/// Build the typed HIR for `fn count() -> Int { for x in 0..5 { } 42 }`.
fn for_range_body() -> (Body, TypeckResults, &'static str) {
    let src = "fn count() -> Int { for x in 0..5 { } 42 }";
    let mut b = BodyBuilder::new();
    let start = b.alloc(ExprKind::Lit(Lit::Int), span(29, 30)); // `0`
    let end = b.alloc(ExprKind::Lit(Lit::Int), span(32, 33)); // `5`
    let range = b.alloc(
        ExprKind::Range {
            start,
            end,
            inclusive: false,
        },
        span(29, 33),
    );
    let inner = b.alloc(
        ExprKind::Block {
            stmts: vec![],
            tail: None,
        },
        span(34, 37),
    );
    let for_id = b.alloc(
        ExprKind::For {
            pattern: ck_hir::Pattern {
                kind: ck_hir::PatternKind::Binder(ck_hir::LocalId(0)),
                span: span(24, 25), // `x`
            },
            iterable: range,
            body: inner,
        },
        span(20, 37),
    );
    let tail = b.alloc(ExprKind::Lit(Lit::Int), span(38, 40)); // `42`
    let block = b.alloc(
        ExprKind::Block {
            stmts: vec![Stmt {
                kind: StmtKind::Expr(for_id),
                span: span(20, 37),
            }],
            tail: Some(tail),
        },
        span(18, 42),
    );
    let hir = b.finish(block);
    let mut types = TypeckResults {
        leaf_reprs: test_leafs(),
        ..TypeckResults::default()
    };
    types.types.insert(start, int());
    types.types.insert(end, int());
    types.types.insert(inner, Ty::Unit);
    types.types.insert(for_id, Ty::Unit);
    types.types.insert(tail, int());
    types.types.insert(block, int());
    (hir, types, src)
}

fn lower_for(facts: LoopFacts) -> Result<floor_ir::Body, LowerError> {
    let (hir, types, src) = for_range_body();
    lower_body_full(
        &hir,
        &types,
        src,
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
        TestFacts::default(),
        facts,
        &ck_lower::StateFacts::default(),
        ck_lower::SchedulerFacts::default(),
    )
}

/// A `for` over a literal-endpoint range lowers to the back-edged CFG with
/// the binder bound to the counter and the exclusive `i < 5` head — and,
/// statically bounded by construction, NO exceeded call and NO Trap block
/// (unlike `while<N>`'s enforced declaration).
#[test]
fn for_over_a_literal_range_lowers_to_a_back_edged_cfg_without_a_guard() {
    // A `for` needs no armed Bounds fn — bounded by construction.
    let floor = lower_for(LoopFacts::default()).expect("lowers unarmed");
    assert!(floor.iter().all(|e| e.span.start < e.span.end));

    let mut back_edge = false;
    let mut trapped = false;
    for (i, block) in floor.blocks().iter().enumerate() {
        match &block.terminator {
            Terminator::Jump { block: target, .. } if (target.0 as usize) < i => back_edge = true,
            Terminator::Trap => trapped = true,
            _ => {}
        }
    }
    assert!(back_edge, "the loop back-edge jumps to an earlier block");
    assert!(
        !trapped,
        "a statically-bounded for has no exceeded/Trap path"
    );

    // The exclusive head compare `i < 5` exists.
    let head_const_5 = floor.iter().any(|e| {
        matches!(
            &e.kind,
            floor_ir::ExprKind::ScalarOp { op: ScalarBinOp::Lt, b, .. }
                if matches!(floor.expr(*b).kind, floor_ir::ExprKind::Const(ConstVal::Int { bits: 5, .. }))
        )
    });
    assert!(
        head_const_5,
        "the head compares the counter against the end 5"
    );

    // The binder binds the counter: a Let of LocalId(0) exists.
    let binder_bound = floor.blocks().iter().flat_map(|b| &b.stmts).any(|s| {
        matches!(
            &s.kind,
            floor_ir::StmtKind::Let {
                binding: floor_ir::LetBinding::Simple(Some(l)),
                ..
            } if *l == ck_hir::LocalId(0)
        )
    });
    assert!(binder_bound, "the for binder is bound each iteration");
}

/// A `for` over anything but a literal range / list literal — here a plain
/// `Ref` iterable standing in for a list-typed param — is the honest
/// `ForIterable` error: a list value carries no runtime length.
#[test]
fn for_over_a_dynamic_iterable_is_an_honest_error() {
    let src = "fn walk(xs: Int) -> Int { for x in xs { } 42 }";
    let mut b = BodyBuilder::new();
    let xs = b.alloc(
        ExprKind::Ref(ck_hir::Resolution::Local(ck_hir::LocalId(0))),
        span(35, 37),
    );
    let inner = b.alloc(
        ExprKind::Block {
            stmts: vec![],
            tail: None,
        },
        span(38, 41),
    );
    let for_id = b.alloc(
        ExprKind::For {
            pattern: ck_hir::Pattern {
                kind: ck_hir::PatternKind::Binder(ck_hir::LocalId(1)),
                span: span(30, 31),
            },
            iterable: xs,
            body: inner,
        },
        span(26, 41),
    );
    let block = b.alloc(
        ExprKind::Block {
            stmts: vec![Stmt {
                kind: StmtKind::Expr(for_id),
                span: span(26, 41),
            }],
            tail: None,
        },
        span(24, 46),
    );
    let hir = b.finish(block);
    let types = TypeckResults {
        leaf_reprs: test_leafs(),
        ..TypeckResults::default()
    };
    let err = lower_body_full(
        &hir,
        &types,
        src,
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
        TestFacts::default(),
        LoopFacts::default(),
        &ck_lower::StateFacts::default(),
        ck_lower::SchedulerFacts::default(),
    )
    .expect_err("a dynamic iterable must not lower");
    assert!(matches!(err, LowerError::ForIterable(_)), "got {err:?}");
}
