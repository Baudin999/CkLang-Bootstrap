//! Unit tier for the **bounded compile-time evaluator** (`ck_types::bounded_eval`).
//!
//! Hand-built HIR bodies + hand-supplied provider side-tables (the same shape
//! `build_const_eval_bodies` settles from a real compile) exercise the evaluator
//! in isolation: the scalar opcode fold, `MethodCall` resolution (data-last
//! order), `while<N>` bound enforcement, the total step-budget backstop, the
//! memory round-trip (`mmap`/`store`/`load` with turbofish widths), and a
//! `match` over an `Option`-shaped variant. Every failure is a soft, precise
//! [`EvalError`] — no panics, no fabricated values.

use std::sync::Arc;

use ck_hir::{
    Arm, BodyBuilder, ExprKind, FieldInit, FnId, ItemRef, LeafRepr, Lit, LocalId, Pattern,
    PatternKind, Resolution, Stmt, StmtKind, Symbol, TypeId,
};
use ck_span::{BytePos, FileId, Span};
use ck_types::{BoundedEvaluator, CallScalar, ConstEvalBodies, EvalError, Value};

/// A source accumulator: appends a literal's text and hands back the span that
/// covers it, so the evaluator can read the value back from the span (the HIR
/// records only the `Lit` kind).
#[derive(Default)]
struct Src {
    text: String,
}

impl Src {
    fn span(&mut self, lit: &str) -> Span {
        let start = u32::try_from(self.text.len()).expect("test src fits u32");
        self.text.push_str(lit);
        let end = u32::try_from(self.text.len()).expect("test src fits u32");
        self.text.push(' ');
        Span::new(FileId(0), BytePos(start), BytePos(end))
    }

    fn finish(self) -> Arc<str> {
        Arc::from(self.text.as_str())
    }
}

const CALLER: FnId = FnId(1);
const IADD: FnId = FnId(10);
const ADD_IMPL: FnId = FnId(11);
const STORE: FnId = FnId(12);
const LOAD: FnId = FnId(13);

/// The `Int` word an integer leaf runs at: the scalar a real compile settles
/// for every floor-leaf call from its turbofish or its result type.
const WORD: CallScalar = CallScalar {
    ty: TypeId(0),
    repr: LeafRepr::word_int(),
    operand: None,
};

/// A leaf provider carrying the scalar-arithmetic + memory opcodes the tests
/// fold through.
fn base_provider() -> ConstEvalBodies {
    let mut p = ConstEvalBodies::new();
    p.insert_opcode(IADD, "iadd".to_owned());
    p.insert_opcode(STORE, "store".to_owned());
    p.insert_opcode(LOAD, "load".to_owned());
    p
}

/// A direct `Call` to the `iadd` leaf over two int literals folds by opcode.
#[test]
fn scalar_call_over_literals_folds_by_opcode() {
    let mut p = base_provider();
    let mut src = Src::default();
    let mut b = BodyBuilder::new();
    let a = b.alloc(ExprKind::Lit(Lit::Int), src.span("3"));
    let c = b.alloc(ExprKind::Lit(Lit::Int), src.span("4"));
    let callee = b.alloc(
        ExprKind::Ref(Resolution::Item(ItemRef::Fn(IADD))),
        src.span("iadd"),
    );
    let call = b.alloc(
        ExprKind::Call {
            callee,
            args: vec![a, c],
        },
        src.span("call"),
    );
    p.insert_body(CALLER, b.finish(call));
    p.insert_src(CALLER, src.finish());
    p.insert_call_scalar(CALLER, call, WORD);

    p.prepare();
    let mut ev = BoundedEvaluator::new(&p);
    assert_eq!(ev.evaluate(CALLER, vec![]), Ok(Value::Int(7)));
}

/// The same `iadd` with no scalar settled for its call folds nothing: an
/// integer leaf runs at a type, and the evaluator never guesses one.
#[test]
fn an_integer_leaf_with_no_scalar_folds_nothing() {
    let mut p = base_provider();
    let mut src = Src::default();
    let mut b = BodyBuilder::new();
    let a = b.alloc(ExprKind::Lit(Lit::Int), src.span("3"));
    let c = b.alloc(ExprKind::Lit(Lit::Int), src.span("4"));
    let callee = b.alloc(
        ExprKind::Ref(Resolution::Item(ItemRef::Fn(IADD))),
        src.span("iadd"),
    );
    let call = b.alloc(
        ExprKind::Call {
            callee,
            args: vec![a, c],
        },
        src.span("call"),
    );
    p.insert_body(CALLER, b.finish(call));
    p.insert_src(CALLER, src.finish());

    p.prepare();
    let mut ev = BoundedEvaluator::new(&p);
    assert_eq!(ev.evaluate(CALLER, vec![]), Err(EvalError::Unresolved));
}

/// `a + b` — a data-last `MethodCall` — resolves through its recorded impl
/// target and evaluates in operand order (`add(a, b)`, receiver last).
#[test]
fn method_call_resolves_data_last() {
    let mut p = base_provider();

    // add impl: iadd(Local0, Local1) — forwards its two params.
    let mut ib = BodyBuilder::new();
    let s0 = Span::new(FileId(1), BytePos(0), BytePos(1));
    let l0 = ib.alloc(ExprKind::Ref(Resolution::Local(LocalId(0))), s0);
    let l1 = ib.alloc(ExprKind::Ref(Resolution::Local(LocalId(1))), s0);
    let icallee = ib.alloc(ExprKind::Ref(Resolution::Item(ItemRef::Fn(IADD))), s0);
    let icall = ib.alloc(
        ExprKind::Call {
            callee: icallee,
            args: vec![l0, l1],
        },
        s0,
    );
    p.insert_body(ADD_IMPL, ib.finish(icall));
    p.insert_src(ADD_IMPL, Arc::from(""));
    p.insert_call_scalar(ADD_IMPL, icall, WORD);

    // caller: `5 + 9` → MethodCall{ receiver: 9, args: [5] }.
    let mut src = Src::default();
    let mut b = BodyBuilder::new();
    let lhs = b.alloc(ExprKind::Lit(Lit::Int), src.span("5"));
    let rhs = b.alloc(ExprKind::Lit(Lit::Int), src.span("9"));
    let mc = b.alloc(
        ExprKind::MethodCall {
            receiver: rhs,
            method: Symbol(0),
            method_span: Span::new(FileId(0), BytePos(0), BytePos(1)),
            args: vec![lhs],
        },
        src.span("+"),
    );
    p.insert_body(CALLER, b.finish(mc));
    p.insert_src(CALLER, src.finish());
    p.insert_method_target(CALLER, mc, ADD_IMPL);

    p.prepare();
    let mut ev = BoundedEvaluator::new(&p);
    assert_eq!(ev.evaluate(CALLER, vec![]), Ok(Value::Int(14)));
}

/// A `while<4>` whose condition (`1 == 1`) never falsifies raises
/// [`EvalError::BoundExceeded`] at the 5th iteration — the compile-time twin of
/// `IterationBound::Exceeded`, never a spin.
#[test]
fn while_past_its_bound_is_a_bounded_error() {
    let mut p = base_provider();
    let mut src = Src::default();
    let mut b = BodyBuilder::new();
    // condition: `1 == 1`-ish — just the literal `1` (truthy, always loops).
    let cond = b.alloc(ExprKind::Lit(Lit::Int), src.span("1"));
    let body = b.alloc(
        ExprKind::Block {
            stmts: vec![],
            tail: None,
        },
        src.span("body"),
    );
    let wh = b.alloc(
        ExprKind::While {
            bound: Some(4),
            condition: cond,
            body,
        },
        src.span("while"),
    );
    p.insert_body(CALLER, b.finish(wh));
    p.insert_src(CALLER, src.finish());

    p.prepare();
    let mut ev = BoundedEvaluator::new(&p);
    assert_eq!(
        ev.evaluate(CALLER, vec![]),
        Err(EvalError::BoundExceeded(4))
    );
}

/// A tiny step budget backstops even a within-bound loop: a `while<1000>` set
/// against a 5-step budget halts with [`EvalError::StepBudget`].
#[test]
fn step_budget_backstops_a_runaway_composition() {
    let mut p = base_provider();
    let mut src = Src::default();
    let mut b = BodyBuilder::new();
    let cond = b.alloc(ExprKind::Lit(Lit::Int), src.span("1"));
    let body = b.alloc(
        ExprKind::Block {
            stmts: vec![],
            tail: None,
        },
        src.span("body"),
    );
    let wh = b.alloc(
        ExprKind::While {
            bound: Some(1000),
            condition: cond,
            body,
        },
        src.span("while"),
    );
    p.insert_body(CALLER, b.finish(wh));
    p.insert_src(CALLER, src.finish());

    p.prepare();
    let mut ev = BoundedEvaluator::new(&p);
    ev.set_step_budget(5);
    assert_eq!(ev.evaluate(CALLER, vec![]), Err(EvalError::StepBudget));
}

/// A `store::<Int>` then `load::<Int>` through a region handle round-trips the
/// exact word — memory emulation with the call-site turbofish widths.
#[test]
fn memory_store_load_roundtrips_a_word() {
    let mut p = base_provider();
    let mut src = Src::default();
    let mut b = BodyBuilder::new();
    // The region parameter (Local0) — a `Region { offset, size }` record.
    let sp = |a: u32| Span::new(FileId(0), BytePos(a), BytePos(a + 1));

    // handle = iadd(param0.offset, 0) — computed twice (store + load site).
    let make_handle = |b: &mut BodyBuilder, src: &mut Src| {
        let region = b.alloc(ExprKind::Ref(Resolution::Local(LocalId(0))), sp(0));
        // The region's offset field carries the reserved sentinel symbol the
        // evaluator's `region_value` builds it with.
        let offset = b.alloc(
            ExprKind::FieldAccess {
                receiver: region,
                field_name: Symbol(u32::MAX),
            },
            sp(0),
        );
        let zero = b.alloc(ExprKind::Lit(Lit::Int), src.span("0"));
        let iadd_callee = b.alloc(ExprKind::Ref(Resolution::Item(ItemRef::Fn(IADD))), sp(0));
        b.alloc(
            ExprKind::Call {
                callee: iadd_callee,
                args: vec![offset, zero],
            },
            sp(0),
        )
    };

    let h_store = make_handle(&mut b, &mut src);
    let val = b.alloc(ExprKind::Lit(Lit::Int), src.span("48059"));
    let store_callee = b.alloc(ExprKind::Ref(Resolution::Item(ItemRef::Fn(STORE))), sp(0));
    let store_call = b.alloc(
        ExprKind::Call {
            callee: store_callee,
            args: vec![h_store, val],
        },
        sp(0),
    );

    let h_load = make_handle(&mut b, &mut src);
    let load_callee = b.alloc(ExprKind::Ref(Resolution::Item(ItemRef::Fn(LOAD))), sp(0));
    let load_call = b.alloc(
        ExprKind::Call {
            callee: load_callee,
            args: vec![h_load],
        },
        sp(0),
    );

    let block = b.alloc(
        ExprKind::Block {
            stmts: vec![Stmt {
                kind: StmtKind::Expr(store_call),
                span: sp(0),
            }],
            tail: Some(load_call),
        },
        sp(0),
    );
    p.insert_body(CALLER, b.finish(block));
    p.insert_src(CALLER, src.finish());
    // Both memory calls move a full 8-byte word, and each handle's `iadd`
    // runs at the address word.
    p.insert_call_scalar(CALLER, store_call, WORD);
    p.insert_call_scalar(CALLER, load_call, WORD);
    p.insert_call_scalar(CALLER, h_store, WORD);
    p.insert_call_scalar(CALLER, h_load, WORD);

    p.prepare();
    let mut ev = BoundedEvaluator::new(&p);
    let region = ev.empty_region(64).expect("region");
    assert_eq!(ev.evaluate(CALLER, vec![region]), Ok(Value::Int(48059)));
}

/// A `match` over a `Some(3)` variant binds the payload and yields it; the
/// `None` arm is skipped. Variant heads come from the recorded span→TypeId map
/// (the tag is not in the HIR pattern).
#[test]
fn match_over_option_binds_the_payload() {
    let some_ty = TypeId(100);
    let none_ty = TypeId(101);
    let mut p = base_provider();
    let mut src = Src::default();
    let mut b = BodyBuilder::new();
    let sp = |a: u32| Span::new(FileId(0), BytePos(a), BytePos(a + 1));

    // scrutinee: Some(3) = Call{ callee: Ref(Variant(some_ty)), [3] }.
    let three = b.alloc(ExprKind::Lit(Lit::Int), src.span("3"));
    let some_ctor = b.alloc(ExprKind::Ref(Resolution::Variant(some_ty)), sp(0));
    let scrut = b.alloc(
        ExprKind::Call {
            callee: some_ctor,
            args: vec![three],
        },
        sp(0),
    );

    // arm 0: Some(v) -> v.
    let v_local = LocalId(0);
    let some_pat_span = sp(20);
    let some_pat = Pattern {
        kind: PatternKind::Variant {
            subpatterns: vec![Pattern {
                kind: PatternKind::Binder(v_local),
                span: sp(21),
            }],
        },
        span: some_pat_span,
    };
    let arm0_body = b.alloc(ExprKind::Ref(Resolution::Local(v_local)), sp(0));

    // arm 1: None -> 0.
    let none_pat_span = sp(30);
    let none_pat = Pattern {
        kind: PatternKind::Variant {
            subpatterns: vec![],
        },
        span: none_pat_span,
    };
    let arm1_body = b.alloc(ExprKind::Lit(Lit::Int), src.span("0"));

    let m = b.alloc(
        ExprKind::Match {
            scrutinee: scrut,
            arms: vec![
                Arm {
                    pattern: some_pat,
                    guard: None,
                    body: arm0_body,
                },
                Arm {
                    pattern: none_pat,
                    guard: None,
                    body: arm1_body,
                },
            ],
        },
        sp(0),
    );
    p.insert_body(CALLER, b.finish(m));
    p.insert_src(CALLER, src.finish());
    p.insert_variant_head(CALLER, some_pat_span, some_ty);
    p.insert_variant_head(CALLER, none_pat_span, none_ty);

    p.prepare();
    let mut ev = BoundedEvaluator::new(&p);
    assert_eq!(ev.evaluate(CALLER, vec![]), Ok(Value::Int(3)));
}

/// A record construction + field read: `Region { offset: 7, size: 64 }.offset`
/// evaluates to `7` — the `os_acquire`/`address_at` field path.
#[test]
fn record_construction_and_field_access() {
    let mut p = base_provider();
    let mut src = Src::default();
    let mut b = BodyBuilder::new();
    let sp = |a: u32| Span::new(FileId(0), BytePos(a), BytePos(a + 1));
    let off_sym = Symbol(7);
    let size_sym = Symbol(8);
    let off_val = b.alloc(ExprKind::Lit(Lit::Int), src.span("7"));
    let size_val = b.alloc(ExprKind::Lit(Lit::Int), src.span("64"));
    let rec = b.alloc(
        ExprKind::Record {
            ty: None,
            fields: vec![
                FieldInit {
                    name: off_sym,
                    name_span: sp(0),
                    value: off_val,
                },
                FieldInit {
                    name: size_sym,
                    name_span: sp(0),
                    value: size_val,
                },
            ],
        },
        sp(0),
    );
    let access = b.alloc(
        ExprKind::FieldAccess {
            receiver: rec,
            field_name: off_sym,
        },
        sp(0),
    );
    p.insert_body(CALLER, b.finish(access));
    p.insert_src(CALLER, src.finish());

    p.prepare();
    let mut ev = BoundedEvaluator::new(&p);
    assert_eq!(ev.evaluate(CALLER, vec![]), Ok(Value::Int(7)));
}

/// An unimplemented HIR form fails soft — a precise [`EvalError::NotEvaluable`],
/// never a panic.
#[test]
fn unimplemented_form_is_a_soft_error() {
    let mut p = base_provider();
    let mut b = BodyBuilder::new();
    let sp = Span::new(FileId(0), BytePos(0), BytePos(1));
    let root = b.alloc(ExprKind::Unsupported, sp);
    p.insert_body(CALLER, b.finish(root));
    p.insert_src(CALLER, Arc::from(""));

    p.prepare();
    let mut ev = BoundedEvaluator::new(&p);
    assert!(matches!(
        ev.evaluate(CALLER, vec![]),
        Err(EvalError::NotEvaluable(_))
    ));
}

/// `u8` narrowed from the `Int` word: the conversion the provider settles for
/// a `::` or an annotated `let`.
const TO_U8: CallScalar = CallScalar {
    ty: TypeId(3),
    repr: LeafRepr {
        size: 8,
        signed: false,
        float: false,
    },
    operand: Some(LeafRepr::word_int()),
};

/// A body `(n)::u8` over the literal `n`, its `::` carrying [`TO_U8`].
fn coerce_body(n: &str) -> ConstEvalBodies {
    let mut p = base_provider();
    let mut src = Src::default();
    let mut b = BodyBuilder::new();
    let lit = b.alloc(ExprKind::Lit(Lit::Int), src.span(n));
    let coerce = b.alloc(ExprKind::Coerce { value: lit }, src.span("coerce"));
    p.insert_body(CALLER, b.finish(coerce));
    p.insert_src(CALLER, src.finish());
    p.insert_call_scalar(CALLER, coerce, TO_U8);
    p.prepare();
    p
}

/// `(200)::u8` carries 200, and `(300)::u8` refuses at compile time exactly as
/// the running binary's fit guard raises: the evaluator no longer carries 300
/// through a byte.
#[test]
fn a_coercion_carries_the_value_or_refuses() {
    let fits = coerce_body("200");
    assert_eq!(
        BoundedEvaluator::new(&fits).evaluate(CALLER, vec![]),
        Ok(Value::Int(200))
    );
    let past = coerce_body("300");
    assert!(matches!(
        BoundedEvaluator::new(&past).evaluate(CALLER, vec![]),
        Err(EvalError::Refused(r)) if r.leaf.is_none()
    ));
}

/// `let b: u8 = 300; b`: the annotated `let` converts its value into the
/// binder's type, and 300 is no byte.
#[test]
fn an_annotated_let_converts_its_value() {
    let mut p = base_provider();
    let mut src = Src::default();
    let mut b = BodyBuilder::new();
    let sp = Span::new(FileId(0), BytePos(0), BytePos(1));
    let lit = b.alloc(ExprKind::Lit(Lit::Int), src.span("300"));
    let read = b.alloc(ExprKind::Ref(Resolution::Local(LocalId(0))), sp);
    let block = b.alloc(
        ExprKind::Block {
            stmts: vec![Stmt {
                kind: StmtKind::Let {
                    pattern: Pattern {
                        kind: PatternKind::Binder(LocalId(0)),
                        span: sp,
                    },
                    value: lit,
                    mutable: false,
                },
                span: sp,
            }],
            tail: Some(read),
        },
        sp,
    );
    p.insert_body(CALLER, b.finish(block));
    p.insert_src(CALLER, src.finish());
    p.insert_slot_scalar(CALLER, lit, TO_U8);
    p.prepare();
    assert!(matches!(
        BoundedEvaluator::new(&p).evaluate(CALLER, vec![]),
        Err(EvalError::Refused(_))
    ));
}
