//! Gating goldens for the **LC5 payload tier** of the `HIR → Floor IR` pass:
//! a payload variant is a **tagged record** (variants ARE records, `data` is
//! sugar), so construction and payload-`match` destructure desugar as a
//! COMPOSITION of the existing LC3 primitives — `FrameAlloc(union size)` +
//! `Store` tag + `Store` payload for the construction; a tag `Load` at offset
//! 0 + `IntOp::Eq` `Branch` for the arm test; a payload-slot `Load` into the
//! binder for the destructure. No new Floor node.
//!
//! Fixtures build the typed HIR by hand (the sibling `lowering.rs` style) and
//! thread the driver-shaped [`ck_lower::VariantFacts`] the real `ckc` builds
//! (`ck_driver::compile::maps::build_variant_facts`): arm-head variants,
//! tags, and the per-union tagged-record layout. The honesty directions are
//! gated too: no facts (the actor / test / mock paths) and an inexpressible
//! union layout are real spanned errors, never a guessed frame.

use ck_hir::{Arm, Body, BodyBuilder, ExprKind, Lit, LocalId, Pattern, PatternKind, Resolution};
use ck_span::{BytePos, FileId, Span};
use ck_types::TypeckResults;

use ck_lower::floor_ir::{self, ConstVal, IntBinOp, Terminator};
use ck_lower::layout::ValueRepr;
use ck_lower::{
    ListMethods, LowerError, PayloadSlot, VariantFacts, VariantLayout, lower_body, lower_body_with,
};

fn span(start: u32, end: u32) -> Span {
    Span::new(FileId(0), BytePos(start), BytePos(end))
}

/// The HIR of `{ match m { Maybe::Some(x) -> 1 _ -> 0 } }` — the payload-match
/// fixture (LC5). Returns the body and the pattern span the facts key by.
fn payload_match_hir() -> (Body, Span) {
    let mut b = BodyBuilder::new();
    let scrut = b.alloc(ExprKind::Ref(Resolution::Local(LocalId(0))), span(8, 9));
    let one = b.alloc(ExprKind::Lit(Lit::Int), span(30, 31));
    let zero = b.alloc(ExprKind::Lit(Lit::Int), span(37, 38));
    let pattern_span = span(12, 26);
    let arms = vec![
        Arm {
            pattern: Pattern {
                kind: PatternKind::Variant {
                    subpatterns: vec![Pattern {
                        kind: PatternKind::Binder(LocalId(1)),
                        span: span(24, 25),
                    }],
                },
                span: pattern_span,
            },
            guard: None,
            body: one,
        },
        Arm {
            pattern: Pattern {
                kind: PatternKind::Wildcard,
                span: span(32, 33),
            },
            guard: None,
            body: zero,
        },
    ];
    let mtch = b.alloc(
        ExprKind::Match {
            scrutinee: scrut,
            arms,
        },
        span(2, 40),
    );
    let block = b.alloc(
        ExprKind::Block {
            stmts: vec![],
            tail: Some(mtch),
        },
        span(0, 42),
    );
    (b.finish(block), pattern_span)
}

/// The HIR of `{ Maybe::Some(42) }` — the payload-construction fixture: a
/// `Call` whose callee is the variant reference (`TypeId(1)`).
fn payload_ctor_hir() -> Body {
    let mut b = BodyBuilder::new();
    let callee = b.alloc(
        ExprKind::Ref(Resolution::Variant(ck_hir::TypeId(1))),
        span(2, 13),
    );
    let arg = b.alloc(ExprKind::Lit(Lit::Int), span(14, 16));
    let call = b.alloc(
        ExprKind::Call {
            callee,
            args: vec![arg],
        },
        span(2, 17),
    );
    let block = b.alloc(
        ExprKind::Block {
            stmts: vec![],
            tail: Some(call),
        },
        span(0, 19),
    );
    b.finish(block)
}

/// The driver-shaped facts for the `Maybe` fixture: `Maybe::Some` = `TypeId(1)`
/// tag 0 with one `Int` payload slot at offset 8; the union frame is 16 bytes
/// (tag word + max-of-cases).
fn maybe_facts(arm_span: Option<Span>) -> VariantFacts {
    let some = ck_hir::TypeId(1);
    let mut facts = VariantFacts::new();
    if let Some(s) = arm_span {
        facts.insert_arm(s, some);
    }
    facts.insert_tag(some, 0);
    facts.insert_mixed(
        some,
        Some(VariantLayout {
            union_size: 16,
            slots: vec![PayloadSlot {
                offset: 8,
                repr: ValueRepr::Int,
            }],
        }),
    );
    facts
}

/// A payload `match` lowered with **no** driver facts (the actor / test / mock
/// paths) is an HONEST pass error — never a half-lowered body.
#[test]
fn payload_match_without_facts_is_an_honest_lower_error() {
    let src = "{ match m { Maybe::Some(x) -> 1 _ -> 0 } }";
    let (hir, pattern_span) = payload_match_hir();
    let err = lower_body(&hir, &TypeckResults::default(), src).expect_err("payload match");
    assert_eq!(err, LowerError::MissingVariantTag(pattern_span));
}

/// LC5: with the driver's facts, a payload arm desugars to a **tag `Load` at
/// offset 0 + `IntOp::Eq` compare** in the test block and a **payload-slot
/// `Load` bound to the binder** in the arm block — the tagged-record repr
/// through the existing LC3 primitives, no new node.
#[test]
fn payload_match_lowers_to_tag_compare_and_slot_binder_load() {
    let src = "{ match m { Maybe::Some(x) -> 1 _ -> 0 } }";
    let (hir, pattern_span) = payload_match_hir();
    let facts = maybe_facts(Some(pattern_span));

    let floor = lower_body_with(
        &hir,
        &TypeckResults::default(),
        src,
        ListMethods::default(),
        &[],
        &facts,
        &ck_lower::GenericStamps::default(),
    )
    .expect("payload match lowers (LC5)");
    assert!(
        floor.iter().all(|e| e.span.start < e.span.end),
        "projection"
    );

    // Test block: Branch on `Load(scrut, 0, Int) == Const(0)`.
    let test0 = &floor.blocks()[0];
    let Terminator::Branch { cond, .. } = test0.terminator else {
        panic!("the payload arm's test block branches");
    };
    let floor_ir::ExprKind::IntOp {
        op: IntBinOp::Eq,
        a,
        b,
    } = floor.expr(cond).kind
    else {
        panic!("the pattern test is a primitive equality");
    };
    let floor_ir::ExprKind::Load { offset: 0, .. } = floor.expr(a).kind else {
        panic!("the compare's scrutinee side loads the TAG word at offset 0");
    };
    assert_eq!(
        floor.expr(b).kind,
        floor_ir::ExprKind::Const(ConstVal::Int(0)),
        "…against the variant's folded tag"
    );

    // Arm block: `let x = Load(scrut, 8, Int)` — the payload slot bind.
    let arm0 = &floor.blocks()[1];
    let bind = arm0
        .stmts
        .iter()
        .find_map(|s| match &s.kind {
            floor_ir::StmtKind::Let {
                binding: floor_ir::LetBinding::Simple(Some(local)),
                value,
            } if *local == LocalId(1) => Some(*value),
            _ => None,
        })
        .expect("the arm block binds the payload binder");
    let floor_ir::ExprKind::Load { offset: 8, .. } = floor.expr(bind).kind else {
        panic!("the binder loads the payload slot at its planned offset");
    };
}

/// LC5: a payload-variant **construction** (`Maybe::Some(42)`, a `Call` on a
/// mixed-union variant callee) desugars to the tagged-record frame:
/// `FrameAlloc(union size)` + `Store` tag at 0 + `Store` payload at its slot,
/// yielding the frame base reference.
#[test]
fn payload_ctor_lowers_to_a_tagged_record_frame() {
    let src = "{ Maybe::Some(42) }";
    let hir = payload_ctor_hir();
    let facts = maybe_facts(None);

    let floor = lower_body_with(
        &hir,
        &TypeckResults::default(),
        src,
        ListMethods::default(),
        &[],
        &facts,
        &ck_lower::GenericStamps::default(),
    )
    .expect("payload construction lowers (LC5)");

    let [entry] = floor.blocks() else {
        panic!("a straight-line construction stays one block");
    };
    // One FrameAlloc of the UNION size (max-of-cases + tag), let-bound.
    let frame = floor
        .iter()
        .any(|e| matches!(e.kind, floor_ir::ExprKind::FrameAlloc { size: 16 }));
    assert!(frame, "the union frame is a 16-byte FrameAlloc");
    // Two Stores: the tag at offset 0, the payload at offset 8.
    let store_offsets: Vec<(u32, i64)> = entry
        .stmts
        .iter()
        .filter_map(|s| match &s.kind {
            floor_ir::StmtKind::Expr(e) => match floor.expr(*e).kind {
                floor_ir::ExprKind::Store { offset, value, .. } => match floor.expr(value).kind {
                    floor_ir::ExprKind::Const(ConstVal::Int(v)) => Some((offset, v)),
                    _ => None,
                },
                _ => None,
            },
            _ => None,
        })
        .collect();
    assert_eq!(
        store_offsets,
        vec![(0, 0), (8, 42)],
        "tag word stored at 0, payload at its slot"
    );
}

/// LC5 honesty: a mixed union the driver marked **inexpressible** (layout
/// `None` — a generic parent, a named payload) never lowers to a guessed
/// frame — constructing it is a real spanned error.
#[test]
fn inexpressible_mixed_union_ctor_is_an_honest_lower_error() {
    let src = "{ Maybe::Some(42) }";
    let hir = payload_ctor_hir();
    let mut facts = VariantFacts::new();
    facts.insert_tag(ck_hir::TypeId(1), 0);
    facts.insert_mixed(ck_hir::TypeId(1), None);

    let err = lower_body_with(
        &hir,
        &TypeckResults::default(),
        src,
        ListMethods::default(),
        &[],
        &facts,
        &ck_lower::GenericStamps::default(),
    )
    .expect_err("an inexpressible union layout must not lower");
    assert_eq!(err, LowerError::PayloadLayout(span(2, 17)));
}
