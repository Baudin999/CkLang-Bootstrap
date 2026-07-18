//! Gating goldens for the pass's `let` lowering — the R2a/R2c binding shapes
//! and the LC3 record-destructure desugaring (split out of `lowering.rs` to
//! stay under the per-crate file-LoC cap, R3).
//!
//! Same by-hand `BodyBuilder` style as `lowering.rs`: each fixture builds the
//! typed HIR a real front-end run would produce, lowers it, and asserts the
//! Floor IR shape — a simple binder stays a `LetBinding::Simple`, and a record
//! destructure desugars **fully in the pass** to `FrameAlloc` + `Store`s +
//! per-field `Load` binds (LC3), never a codegen-side record binding.

use ck_hir::{
    Body, BodyBuilder, ExprKind, Lit, LocalId, Pattern, PatternKind, Resolution, Stmt, StmtKind,
    Symbol,
};
use ck_span::{BytePos, FileId, Span};
use ck_types::TypeckResults;

use ck_lower::floor_ir::{self, ConstVal};
use ck_lower::{ListMethods, VariantFacts, lower_body, lower_body_with};

fn span(start: u32, end: u32) -> Span {
    Span::new(FileId(0), BytePos(start), BytePos(end))
}

// -- R2c: `let`-pattern → `LetBinding` reduction ------------------------------

/// Build a one-statement body `{ let <pattern> = 0; }` — the `let` initializer is
/// an `Int` literal (the binding shape is independent of the value), so the tests
/// below drive `lower_let_binding` directly through the pass. The source is the
/// two-char ` 0 ` window the literal span indexes (the pass folds it).
const LET_SRC: &str = " 0 ";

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
            mutable: false,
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
    let [entry] = floor.blocks() else {
        panic!("one block");
    };
    let floor_ir::StmtKind::Let { binding, .. } = &entry.stmts[0].kind else {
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
        let_binding(&lower_body(&hir, &TypeckResults::default(), LET_SRC).expect("lowers")),
        floor_ir::LetBinding::Simple(Some(LocalId(3))),
    );

    let hir = let_body(PatternKind::Wildcard);
    assert_eq!(
        let_binding(&lower_body(&hir, &TypeckResults::default(), LET_SRC).expect("lowers")),
        floor_ir::LetBinding::Simple(None),
    );
}

/// An irrefutable record destructure `let Point { x, y } = Point { … }` (R2c →
/// LC3) desugars **fully in the pass**: the record literal becomes a
/// `FrameAlloc` bound to a synthetic base local plus one `Store` per field at
/// its planned offset, and each pun binder becomes a simple `let` of a `Load`
/// at its field's offset — no record binding shape survives to codegen.
#[test]
fn record_destructure_desugars_to_frame_loads() {
    let src = "let Point { x, y } = Point { x: 20, y: 22 };";
    let (x, y) = (Symbol(10), Symbol(11));
    let hir = destructure_body(src, (x, y));
    let names = [x, y];
    let floor = lower_body_with(
        &hir,
        &TypeckResults::default(),
        src,
        ListMethods::default(),
        &names,
        &VariantFacts::default(),
        (None, None),
        &ck_lower::GenericStamps::default(),
    )
    .expect("lowers");

    let [entry] = floor.blocks() else {
        panic!("one block");
    };
    // [FrameAlloc bind, Store x, Store y, Load-bind x, Load-bind y].
    assert_eq!(entry.stmts.len(), 5);
    let floor_ir::StmtKind::Let {
        binding: floor_ir::LetBinding::Simple(Some(base)),
        value: alloc,
    } = &entry.stmts[0].kind
    else {
        panic!("first stmt should bind the frame base");
    };
    // Two `Int` fields → a 16-byte frame; the base local is synthetic (above
    // the two binders).
    assert_eq!(
        floor.expr(*alloc).kind,
        floor_ir::ExprKind::FrameAlloc { size: 16 }
    );
    assert_eq!(*base, LocalId(2));
    assert_store(&floor, &entry.stmts[1], (*base, 0, 20));
    assert_store(&floor, &entry.stmts[2], (*base, 8, 22));
    assert_load_bind(&floor, &entry.stmts[3], (LocalId(0), *base, 0));
    assert_load_bind(&floor, &entry.stmts[4], (LocalId(1), *base, 8));
    // The projection: every desugared node still carries a real span.
    assert!(floor.iter().all(|e| e.span.start < e.span.end));
}

/// Assert one `Store(Ref(base), offset, Const(Int value))` effect statement —
/// `parts` is `(base, offset, value)`.
fn assert_store(floor: &floor_ir::Body, stmt: &floor_ir::Stmt, parts: (LocalId, u32, i64)) {
    let (base, offset, value) = parts;
    let floor_ir::StmtKind::Expr(store) = &stmt.kind else {
        panic!("store stmts are effect statements");
    };
    let floor_ir::ExprKind::Store {
        addr,
        offset: off,
        value: v,
    } = &floor.expr(*store).kind
    else {
        panic!("expected a Store, got {:?}", floor.expr(*store).kind);
    };
    assert_eq!(
        floor.expr(*addr).kind,
        floor_ir::ExprKind::Ref(Resolution::Local(base))
    );
    assert_eq!(*off, offset);
    assert_eq!(
        floor.expr(*v).kind,
        floor_ir::ExprKind::Const(ConstVal::int_word(value))
    );
}

/// Assert one `let <local> = Load(Ref(base), offset, Int)` bind — `parts` is
/// `(bound local, base, offset)`.
fn assert_load_bind(floor: &floor_ir::Body, stmt: &floor_ir::Stmt, parts: (LocalId, LocalId, u32)) {
    let (local, base, offset) = parts;
    let floor_ir::StmtKind::Let {
        binding: floor_ir::LetBinding::Simple(Some(bound)),
        value,
    } = &stmt.kind
    else {
        panic!("load binds are simple lets");
    };
    assert_eq!(*bound, local);
    let floor_ir::ExprKind::Load {
        addr,
        offset: off,
        repr,
    } = &floor.expr(*value).kind
    else {
        panic!("expected a Load, got {:?}", floor.expr(*value).kind);
    };
    assert_eq!(
        floor.expr(*addr).kind,
        floor_ir::ExprKind::Ref(Resolution::Local(base))
    );
    assert_eq!(*off, offset);
    assert_eq!(*repr, ck_lower::layout::ValueRepr::Int);
}

/// Build `{ let Point { x, y } = Point { x: 20, y: 22 }; }` against `src`
/// (the literal spans index the `20` / `22` windows).
fn destructure_body(src: &str, names: (Symbol, Symbol)) -> Body {
    let (x, y) = names;
    let s = span(0, 44);
    let mut b = BodyBuilder::new();
    let v_x = b.alloc(ExprKind::Lit(Lit::Int), span(32, 34));
    let v_y = b.alloc(ExprKind::Lit(Lit::Int), span(39, 41));
    assert_eq!(&src[32..34], "20");
    assert_eq!(&src[39..41], "22");
    let record = b.alloc(
        ExprKind::Record {
            ty: Some(Resolution::Item(ck_hir::ItemRef::Type(ck_hir::TypeId(7)))),
            fields: vec![
                ck_hir::FieldInit {
                    name: x,
                    name_span: span(29, 30),
                    value: v_x,
                },
                ck_hir::FieldInit {
                    name: y,
                    name_span: span(36, 37),
                    value: v_y,
                },
            ],
        },
        span(21, 43),
    );
    let stmt = Stmt {
        kind: StmtKind::Let {
            pattern: Pattern {
                kind: PatternKind::Variant {
                    subpatterns: vec![
                        Pattern {
                            kind: PatternKind::Binder(LocalId(0)),
                            span: span(12, 13),
                        },
                        Pattern {
                            kind: PatternKind::Binder(LocalId(1)),
                            span: span(15, 16),
                        },
                    ],
                },
                span: span(4, 18),
            },
            value: record,
            mutable: false,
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

/// A record-shaped pattern lowered with NO binder names available (the empty
/// slice a call site that does not thread them supplies) is an honest
/// [`ck_lower::LowerError::Destructure`] — never a silent mis-bind against a
/// guessed field (before LC3 the same rejection was deferred to codegen via
/// `Simple(None)`).
#[test]
fn record_destructure_without_names_is_a_pass_error() {
    let hir = let_body(PatternKind::Variant {
        subpatterns: vec![Pattern {
            kind: PatternKind::Binder(LocalId(0)),
            span: span(1, 2),
        }],
    });
    let err = lower_body(&hir, &TypeckResults::default(), LET_SRC).expect_err("no names");
    assert!(matches!(err, ck_lower::LowerError::Destructure(_)));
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
        let_binding(&lower_body(&hir, &TypeckResults::default(), LET_SRC).expect("lowers")),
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
        let_binding(&lower_body(&hir, &TypeckResults::default(), LET_SRC).expect("lowers")),
        floor_ir::LetBinding::Simple(None),
    );
}
