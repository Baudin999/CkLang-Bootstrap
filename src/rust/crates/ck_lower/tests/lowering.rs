//! Gating goldens for the `HIR → Floor IR` pass (LC2: the block-based body +
//! primitive scalar tier).
//!
//! Each fixture builds the typed HIR body a real front-end run would produce
//! for the named source (the by-hand `BodyBuilder` style `ck_hir`'s own unit
//! tests use — this drives the pass directly without re-exercising
//! lex/parse/resolve/typeck), lowers it, and asserts the desugaring: literals
//! fold to `Const` (the pass reads the source **once**), typed-scalar operators
//! fold to the primitive `IntOp`, a scalar `match` becomes a `Branch`/`Jump`
//! decision tree merging through a block param, the **source spans are
//! preserved / inherited** (the projection invariant), and the **computed type
//! rides the side-table**.

use ck_hir::{
    Arm, BinOp, Body, BodyBuilder, ExprKind, Lit, LocalId, Pattern, PatternKind, Resolution,
};
use ck_span::{BytePos, FileId, Span};
use ck_types::{Primitive, Ty, TypeckResults};

use ck_lower::floor_ir::{self, ConstVal, IntBinOp, Terminator};
use ck_lower::lower_body;

fn span(start: u32, end: u32) -> Span {
    Span::new(FileId(0), BytePos(start), BytePos(end))
}

fn int() -> Ty {
    Ty::Primitive(Primitive::Int)
}

fn bool_ty() -> Ty {
    Ty::Primitive(Primitive::Bool)
}

/// `fn answer() -> Int { 42 }` — the literal-returning body: the entry block
/// returns a folded `Const(Int 42)`, spanned at the literal and typed `Int`.
#[test]
fn literal_returns_lowers_to_a_typed_spanned_const() {
    let src = "fn answer() -> Int { 42 }";
    let lit_span = span(21, 23); // `42`
    let block_span = span(19, 25); // `{ 42 }`

    let mut b = BodyBuilder::new();
    let lit = b.alloc(ExprKind::Lit(Lit::Int), lit_span);
    let block = b.alloc(
        ExprKind::Block {
            stmts: vec![],
            tail: Some(lit),
        },
        block_span,
    );
    let hir: Body = b.finish(block);

    let mut types = TypeckResults::default();
    types.types.insert(lit, int());
    types.types.insert(block, int());

    let floor = lower_body(&hir, &types, src).expect("lowers");

    // The projection: every Floor IR node carries a real (non-empty) span.
    assert!(floor.iter().all(|e| e.span.start < e.span.end));

    // One straight-line block returning the folded constant.
    let [entry] = floor.blocks() else {
        panic!("a literal body lowers to one block");
    };
    assert!(entry.stmts.is_empty());
    assert_eq!(entry.span, block_span);
    let Terminator::Return(Some(tail_id)) = entry.terminator else {
        panic!("entry should return the literal");
    };
    let tail_node = floor.expr(tail_id);
    assert_eq!(
        tail_node.kind,
        floor_ir::ExprKind::Const(ConstVal::Int(42)),
        "the literal's value folds onto the node (LC2)"
    );
    assert_eq!(tail_node.span, lit_span);
    assert_eq!(floor.type_of(tail_id), Some(&int()));
}

/// `fn five() -> Int { 2 + 3 }` — typed-scalar arithmetic folds to the
/// primitive `IntOp` over folded `Const` operands.
#[test]
fn typed_int_arith_lowers_to_a_primitive_intop() {
    let src = "fn five() -> Int { 2 + 3 }";
    let lhs_span = span(19, 20); // `2`
    let rhs_span = span(23, 24); // `3`
    let sum_span = span(19, 24); // `2 + 3`
    let block_span = span(17, 26); // `{ 2 + 3 }`

    let mut b = BodyBuilder::new();
    let lhs = b.alloc(ExprKind::Lit(Lit::Int), lhs_span);
    let rhs = b.alloc(ExprKind::Lit(Lit::Int), rhs_span);
    let sum = b.alloc(
        ExprKind::BinaryOp {
            op: BinOp::Add,
            lhs,
            rhs,
        },
        sum_span,
    );
    let block = b.alloc(
        ExprKind::Block {
            stmts: vec![],
            tail: Some(sum),
        },
        block_span,
    );
    let hir: Body = b.finish(block);

    let mut types = TypeckResults::default();
    for id in [lhs, rhs, sum, block] {
        types.types.insert(id, int());
    }

    let floor = lower_body(&hir, &types, src).expect("lowers");
    assert!(floor.iter().all(|e| e.span.start < e.span.end));

    let [entry] = floor.blocks() else {
        panic!("straight-line body lowers to one block");
    };
    let Terminator::Return(Some(sum_id)) = entry.terminator else {
        panic!("entry should return the sum");
    };
    let floor_ir::ExprKind::IntOp { op, a, b } = &floor.expr(sum_id).kind else {
        panic!("a typed-Int `+` folds to the primitive IntOp");
    };
    assert_eq!(*op, IntBinOp::Add);
    assert_eq!(floor.expr(sum_id).span, sum_span);
    assert_eq!(
        floor.expr(*a).kind,
        floor_ir::ExprKind::Const(ConstVal::Int(2))
    );
    assert_eq!(
        floor.expr(*b).kind,
        floor_ir::ExprKind::Const(ConstVal::Int(3))
    );
    assert_eq!(floor.type_of(sum_id), Some(&int()));
}

/// An **untyped** `+` (the mock sliver) stays the transitional `BinaryOp` —
/// codegen keeps dispatching it by operand shape until LC4 / mock typing.
#[test]
fn untyped_add_stays_the_transitional_binaryop() {
    let src = " 2 + 3 ";
    let mut b = BodyBuilder::new();
    let lhs = b.alloc(ExprKind::Lit(Lit::Int), span(1, 2));
    let rhs = b.alloc(ExprKind::Lit(Lit::Int), span(5, 6));
    let sum = b.alloc(
        ExprKind::BinaryOp {
            op: BinOp::Add,
            lhs,
            rhs,
        },
        span(1, 6),
    );
    let hir: Body = b.finish(sum);

    let floor = lower_body(&hir, &TypeckResults::default(), src).expect("lowers");
    let [entry] = floor.blocks() else {
        panic!("one block");
    };
    let Terminator::Return(Some(sum_id)) = entry.terminator else {
        panic!("returns the sum");
    };
    assert!(
        matches!(
            floor.expr(sum_id).kind,
            floor_ir::ExprKind::BinaryOp { op: BinOp::Add, .. }
        ),
        "an untyped `+` must not be guessed scalar"
    );
}

// -- LC2: the scalar `match` → decision tree ---------------------------------

/// The match fixture: `{ match a > b { true -> 1 false -> 42 } }` over two
/// `let`-bound Ints, fully typed. Returns the lowered body and the `match`
/// node's source span.
fn lowered_bool_match() -> (floor_ir::Body, Span) {
    // 0         1         2         3         4
    // 0123456789012345678901234567890123456789012345
    let src = "{ match a > b { true -> 1 false -> 42 } }";
    let match_span = span(2, 40);
    let mut b = BodyBuilder::new();
    let a_ref = b.alloc(ExprKind::Ref(Resolution::Local(LocalId(0))), span(8, 9));
    let b_ref = b.alloc(ExprKind::Ref(Resolution::Local(LocalId(1))), span(12, 13));
    let cmp = b.alloc(
        ExprKind::BinaryOp {
            op: BinOp::Gt,
            lhs: a_ref,
            rhs: b_ref,
        },
        span(8, 13),
    );
    let one = b.alloc(ExprKind::Lit(Lit::Int), span(24, 25));
    let forty2 = b.alloc(ExprKind::Lit(Lit::Int), span(35, 37));
    let arms = vec![
        Arm {
            pattern: Pattern {
                kind: PatternKind::Literal,
                span: span(16, 20), // `true`
            },
            guard: None,
            body: one,
        },
        Arm {
            pattern: Pattern {
                kind: PatternKind::Literal,
                span: span(26, 31), // `false`
            },
            guard: None,
            body: forty2,
        },
    ];
    let mtch = b.alloc(
        ExprKind::Match {
            scrutinee: cmp,
            arms,
        },
        match_span,
    );
    let block = b.alloc(
        ExprKind::Block {
            stmts: vec![],
            tail: Some(mtch),
        },
        span(0, 42),
    );
    let hir: Body = b.finish(block);

    let mut types = TypeckResults::default();
    types.types.insert(cmp, bool_ty());
    types.types.insert(mtch, int());
    for id in [a_ref, b_ref] {
        types.types.insert(id, int());
    }
    let floor = lower_body(&hir, &types, src).expect("lowers");
    assert!(
        floor.iter().all(|e| e.span.start < e.span.end),
        "projection"
    );
    (floor, match_span)
}

/// The decision tree's **test chain**: the scrutinee is evaluated once into a
/// synthetic local; each literal arm branches on an `IntOp::Eq` against a
/// folded `Bool` constant, spanned at the pattern; the exhaustive no-catch-all
/// fallthrough traps.
#[test]
fn scalar_match_desugars_to_a_branch_decision_tree() {
    let (floor, _) = lowered_bool_match();
    let blocks = floor.blocks();
    assert_eq!(blocks.len(), 6, "test0 arm0 test1 arm1 trap merge");

    let test0 = &blocks[0];
    let [scrut_stmt] = test0.stmts.as_slice() else {
        panic!("the scrutinee binds once in the head block");
    };
    let floor_ir::StmtKind::Let {
        binding: floor_ir::LetBinding::Simple(Some(scrut_local)),
        value,
    } = &scrut_stmt.kind
    else {
        panic!("scrutinee Let");
    };
    assert!(scrut_local.0 >= 2, "synthetic local above the HIR's locals");
    assert!(
        matches!(
            floor.expr(*value).kind,
            floor_ir::ExprKind::IntOp {
                op: IntBinOp::Gt,
                ..
            }
        ),
        "the typed comparison folds to the primitive IntOp"
    );
    let Terminator::Branch {
        cond,
        else_block: test1,
        ..
    } = test0.terminator
    else {
        panic!("test0 branches");
    };
    let floor_ir::ExprKind::IntOp {
        op: IntBinOp::Eq,
        a: scrut_read,
        b: konst,
    } = &floor.expr(cond).kind
    else {
        panic!("a literal arm tests IntOp::Eq");
    };
    assert_eq!(
        floor.expr(*scrut_read).kind,
        floor_ir::ExprKind::Ref(Resolution::Local(*scrut_local))
    );
    assert_eq!(
        floor.expr(*konst).kind,
        floor_ir::ExprKind::Const(ConstVal::Bool(true)),
        "`true` folds to the i8 Bool constant"
    );
    assert_eq!(
        floor.expr(cond).span,
        span(16, 20),
        "the compare blames the pattern"
    );

    // test1: `scrut == false`, else the impossible fallthrough traps.
    let Terminator::Branch {
        else_block: trap, ..
    } = floor.block(test1).terminator
    else {
        panic!("test1 branches");
    };
    assert_eq!(floor.block(trap).terminator, Terminator::Trap);
}

/// The decision tree's **merge**: both arm values jump to the merge block,
/// whose one param is the match's value; the body returns a reference to it,
/// spanned at the match (projection) and typed like the match.
#[test]
fn scalar_match_merges_arm_values_through_a_block_param() {
    let (floor, match_span) = lowered_bool_match();
    let Terminator::Branch {
        then_block: arm0,
        else_block: test1,
        ..
    } = floor.blocks()[0].terminator
    else {
        panic!("test0 branches");
    };
    let Terminator::Jump {
        block: merge_id,
        args,
    } = &floor.block(arm0).terminator
    else {
        panic!("arm0 jumps to the merge");
    };
    assert_eq!(
        floor.expr(args[0]).kind,
        floor_ir::ExprKind::Const(ConstVal::Int(1))
    );
    let Terminator::Branch {
        then_block: arm1, ..
    } = floor.block(test1).terminator
    else {
        panic!("test1 branches");
    };
    let Terminator::Jump { block, args } = &floor.block(arm1).terminator else {
        panic!("arm1 jumps to the merge");
    };
    assert_eq!(block, merge_id);
    assert_eq!(
        floor.expr(args[0]).kind,
        floor_ir::ExprKind::Const(ConstVal::Int(42))
    );

    let merge = floor.block(*merge_id);
    assert_eq!(merge.params.len(), 1);
    let Terminator::Return(Some(result)) = merge.terminator else {
        panic!("the body returns the merge value");
    };
    assert_eq!(
        floor.expr(result).kind,
        floor_ir::ExprKind::Ref(Resolution::Local(merge.params[0]))
    );
    assert_eq!(
        floor.expr(result).span,
        match_span,
        "projection: the value blames the match"
    );
    assert_eq!(floor.type_of(result), Some(&int()));
}

/// A `match` with a payload subpattern (`Some(x)`) is an HONEST pass error
/// (LC5 owns payload destructuring) — never a half-lowered body.
#[test]
fn payload_match_is_an_honest_lower_error() {
    let src = "{ match m { Maybe::Some(x) -> 1 _ -> 0 } }";
    let match_span = span(2, 40);
    let mut b = BodyBuilder::new();
    let scrut = b.alloc(ExprKind::Ref(Resolution::Local(LocalId(0))), span(8, 9));
    let one = b.alloc(ExprKind::Lit(Lit::Int), span(30, 31));
    let zero = b.alloc(ExprKind::Lit(Lit::Int), span(37, 38));
    let arms = vec![
        Arm {
            pattern: Pattern {
                kind: PatternKind::Variant {
                    subpatterns: vec![Pattern {
                        kind: PatternKind::Binder(LocalId(1)),
                        span: span(24, 25),
                    }],
                },
                span: span(12, 26),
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
        match_span,
    );
    let block = b.alloc(
        ExprKind::Block {
            stmts: vec![],
            tail: Some(mtch),
        },
        span(0, 42),
    );
    let hir: Body = b.finish(block);

    let err = lower_body(&hir, &TypeckResults::default(), src).expect_err("payload match");
    assert_eq!(err, ck_lower::LowerError::UnsupportedMatch(match_span));
}
