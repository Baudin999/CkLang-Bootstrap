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

use ck_hir::{
    BinOp, Body, BodyBuilder, ExprKind, Lit, LocalId, Pattern, PatternKind, Stmt, StmtKind, Symbol,
};
use ck_span::{BytePos, FileId, Span};
use ck_types::{Primitive, Ty, TypeckResults};

use ck_lower::floor_ir;
use ck_lower::{ListMethods, lower_body, lower_body_with};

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

// -- R2c: `let`-pattern → `LetBinding` reduction ------------------------------

/// Build a one-statement body `{ let <pattern> = 0; }` — the `let` initializer is
/// an `Int` literal (the binding shape is independent of the value), so the tests
/// below drive `lower_let_binding` directly through the pass.
fn let_body(pattern: PatternKind) -> Body {
    let s = span(1, 2);
    let mut b = BodyBuilder::new();
    let value = b.alloc(ExprKind::Lit(Lit::Int), s);
    let stmt = Stmt {
        kind: StmtKind::Let {
            pattern: Pattern {
                kind: pattern,
                span: s,
            },
            value,
        },
        span: s,
    };
    let block = b.alloc(
        ExprKind::Block {
            stmts: vec![stmt],
            tail: None,
        },
        s,
    );
    b.finish(block)
}

/// The lowered `LetBinding` of the body's single `let` statement.
fn let_binding(floor: &floor_ir::Body) -> floor_ir::LetBinding {
    let floor_ir::ExprKind::Block { stmts, .. } = &floor.expr(floor.root()).kind else {
        panic!("root should be a Block");
    };
    let floor_ir::StmtKind::Let { binding, .. } = &stmts[0].kind else {
        panic!("first statement should be a `let`");
    };
    binding.clone()
}

/// A simple `let x = e` lowers to `Simple(Some)`; `_` to `Simple(None)` — the R2a
/// binder path, unchanged by R2c.
#[test]
fn simple_binder_and_wildcard_lower_to_simple() {
    let hir = let_body(PatternKind::Binder(LocalId(3)));
    assert_eq!(
        let_binding(&lower_body(&hir, &TypeckResults::default())),
        floor_ir::LetBinding::Simple(Some(LocalId(3))),
    );

    let hir = let_body(PatternKind::Wildcard);
    assert_eq!(
        let_binding(&lower_body(&hir, &TypeckResults::default())),
        floor_ir::LetBinding::Simple(None),
    );
}

/// An irrefutable record destructure `let Point { x, y } = r` (a `Variant` shape
/// whose sub-patterns are pun binders) lowers to `Record`, one `FieldBind` per
/// binder keyed by the binder's own interned name (the destructured field name).
#[test]
fn record_destructure_lowers_to_field_binds() {
    let (x, y) = (Symbol(10), Symbol(11));
    let hir = let_body(PatternKind::Variant {
        subpatterns: vec![
            Pattern {
                kind: PatternKind::Binder(LocalId(0)),
                span: span(1, 2),
            },
            Pattern {
                kind: PatternKind::Binder(LocalId(1)),
                span: span(1, 2),
            },
        ],
    });
    // `local_names[LocalId(n)]` = the binder's field name.
    let names = [x, y];
    let floor = lower_body_with(
        &hir,
        &TypeckResults::default(),
        ListMethods::default(),
        &names,
    );
    assert_eq!(
        let_binding(&floor),
        floor_ir::LetBinding::Record(vec![
            floor_ir::FieldBind {
                field_name: x,
                local: LocalId(0)
            },
            floor_ir::FieldBind {
                field_name: y,
                local: LocalId(1)
            },
        ]),
    );
}

/// A record-shaped pattern lowered with NO binder names available (the empty
/// slice a call site that does not thread them supplies) drops to `Simple(None)`,
/// which codegen rejects — never a silent mis-bind against a guessed field.
#[test]
fn record_destructure_without_names_drops_to_simple_none() {
    let hir = let_body(PatternKind::Variant {
        subpatterns: vec![Pattern {
            kind: PatternKind::Binder(LocalId(0)),
            span: span(1, 2),
        }],
    });
    assert_eq!(
        let_binding(&lower_body(&hir, &TypeckResults::default())),
        floor_ir::LetBinding::Simple(None),
    );
}

/// The one irrefutable list pattern — a pure `[..rest]` (a single capturing
/// `Rest`) — lowers to `RestList`; any other element shape is `Simple(None)`.
#[test]
fn pure_rest_list_lowers_to_restlist() {
    let hir = let_body(PatternKind::List {
        elements: vec![Pattern {
            kind: PatternKind::Rest {
                binder: Some(LocalId(2)),
            },
            span: span(1, 2),
        }],
    });
    assert_eq!(
        let_binding(&lower_body(&hir, &TypeckResults::default())),
        floor_ir::LetBinding::RestList(LocalId(2)),
    );

    // A fixed element beside the rest is refutable under bounded lists → dropped.
    let hir = let_body(PatternKind::List {
        elements: vec![
            Pattern {
                kind: PatternKind::Binder(LocalId(0)),
                span: span(1, 2),
            },
            Pattern {
                kind: PatternKind::Rest {
                    binder: Some(LocalId(1)),
                },
                span: span(1, 2),
            },
        ],
    });
    assert_eq!(
        let_binding(&lower_body(&hir, &TypeckResults::default())),
        floor_ir::LetBinding::Simple(None),
    );
}
