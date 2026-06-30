//! F1 gating goldens for the `HIR → Floor IR` pass.
//!
//! Each fixture builds the typed HIR body a real front-end run would produce
//! for the named source (the by-hand `BodyBuilder` style `ck_hir`'s own unit
//! tests use — F1 is the pass, not the front-end, so the goldens drive the pass
//! directly without re-exercising lex/parse/resolve/typeck), lowers it, and
//! asserts the Floor IR projection: the same tree shape, the **source spans
//! preserved node-for-node**, and the **computed type recorded** in the side-
//! table.
//!
//! The fn body's root is a `Block` (the resolver's invariant — a body root is
//! always its block), and F1 does **no** unwrapping (that would be a desugar,
//! out of scope), so the literal / arithmetic the fixtures name is the block's
//! *tail* expression, reached through the root block.

use ck_hir::{BinOp, Body, BodyBuilder, ExprKind, Lit};
use ck_span::{BytePos, FileId, Span};
use ck_types::{Primitive, Ty, TypeckResults};

use ck_lower::floor_ir;
use ck_lower::lower_body;

fn span(start: u32, end: u32) -> Span {
    Span::new(FileId(0), BytePos(start), BytePos(end))
}

fn int() -> Ty {
    Ty::Primitive(Primitive::Int)
}

/// `fn answer() -> Int { 42 }` — the literal-returning body. The HIR is a root
/// `Block` whose tail is `Lit::Int` at the span of `42`; every node is typed
/// `Int`. Byte offsets follow the source string above.
#[test]
fn literal_returns_lowers_to_a_typed_spanned_lit() {
    // Spans into `fn answer() -> Int { 42 }`.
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

    let floor = lower_body(&hir, &types);

    // The projection: every Floor IR node carries a real (non-empty) span.
    assert!(floor.iter().all(|e| e.span.start < e.span.end));

    // Root is the body block (F1 does not unwrap it), spanned like the source.
    let root = floor.root();
    let floor_ir::ExprKind::Block { stmts, tail } = &floor.expr(root).kind else {
        panic!("root should be a Block");
    };
    assert!(stmts.is_empty());
    assert_eq!(floor.expr(root).span, block_span);

    // The block's value is `Lit::Int`, with the source span of `42` preserved
    // and `Int` recorded in the type side-table.
    let tail_id = tail.expect("block has a trailing value");
    let tail_node = floor.expr(tail_id);
    assert_eq!(tail_node.kind, floor_ir::ExprKind::Lit(Lit::Int));
    assert_eq!(tail_node.span, lit_span);
    assert_eq!(floor.type_of(tail_id), Some(&int()));
    assert_eq!(floor.type_of(root), Some(&int()));
}

/// `fn five() -> Int { 2 + 3 }` — the arithmetic body. The HIR is a root
/// `Block` whose tail is `2 + 3` (a `BinaryOp` over two `Lit::Int` operands);
/// every node is typed `Int`. Byte offsets follow the source string above.
#[test]
fn literal_arith_lowers_to_a_binaryop_over_lit_operands() {
    // Spans into `fn five() -> Int { 2 + 3 }`.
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

    let floor = lower_body(&hir, &types);

    assert!(floor.iter().all(|e| e.span.start < e.span.end));

    // Root block → its tail is the `BinaryOp`, span preserved.
    let floor_ir::ExprKind::Block { tail, .. } = &floor.expr(floor.root()).kind else {
        panic!("root should be a Block");
    };
    let sum_id = tail.expect("block has a trailing value");
    let floor_ir::ExprKind::BinaryOp { op, lhs, rhs } = &floor.expr(sum_id).kind else {
        panic!("block tail should be a BinaryOp");
    };
    assert_eq!(*op, BinOp::Add);
    assert_eq!(floor.expr(sum_id).span, sum_span);

    // Both operands are `Lit::Int`, spans preserved node-for-node.
    let lhs_node = floor.expr(*lhs);
    let rhs_node = floor.expr(*rhs);
    assert_eq!(lhs_node.kind, floor_ir::ExprKind::Lit(Lit::Int));
    assert_eq!(rhs_node.kind, floor_ir::ExprKind::Lit(Lit::Int));
    assert_eq!(lhs_node.span, lhs_span);
    assert_eq!(rhs_node.span, rhs_span);

    // The computed type rode along onto every lowered node.
    assert_eq!(floor.type_of(sum_id), Some(&int()));
    assert_eq!(floor.type_of(*lhs), Some(&int()));
    assert_eq!(floor.type_of(*rhs), Some(&int()));
}
