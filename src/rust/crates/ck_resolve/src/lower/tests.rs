//! Unit tests for body lowering — the CST -> owned-HIR projection. Split out of
//! `mod.rs` (its child `#[cfg(test)] mod tests`) to hold that file under its R3
//! cap; `use super::*` reaches the lowering internals it exercises.

use super::*;
use crate::{FileRole, ModuleFile, ProjectEffectTable, link_project, resolve_module_bodies};
use ck_hir::{Interner, ItemRef};
use ck_lex::lex;
use ck_parser::parse;
use ck_span::FileId;
use ck_syntax::{DeclHead, child_nodes};

/// Run the real N1→link→N3 pipeline on one page, then lower the first
/// function's body block (which pairs with `bodies[0]`). Returns the
/// lowered body and the populated interner (so a test can resolve an
/// interned field name back to its source text).
fn lower_first_fn_with_interner(src: &str) -> (Body, Interner) {
    let file = FileId(0);
    let parsed = parse(file, lex(file, src));
    let mut interner = Interner::new();
    let linked = link_project(
        [ModuleFile {
            tree: &parsed.tree,
            src,
            role: FileRole::Impl,
        }],
        &mut interner,
    );
    assert!(
        linked.diagnostics.is_empty(),
        "link: {:?}",
        linked.diagnostics
    );
    let (_, scope) = linked.modules.iter().next().expect("one module");
    let effects = ProjectEffectTable::default();
    let resolved = resolve_module_bodies(
        &parsed.tree,
        src,
        scope,
        &linked.modules,
        &effects,
        &mut interner,
    );
    assert!(
        resolved.diagnostics.is_empty(),
        "resolve: {:?}",
        resolved.diagnostics
    );
    let body_node = child_nodes(&parsed.tree)
        .find_map(|n| match DeclHead::from_node(n) {
            Some(DeclHead::Fn(f)) => f.body(),
            _ => None,
        })
        .expect("a fn body block");
    let body = lower_body(body_node, &resolved.bodies[0], src, &mut interner);
    (body, interner)
}

/// As [`lower_first_fn_with_interner`], discarding the interner — the shape
/// the existing tests use. `pub(crate)` so the [`super::match_lower`] test
/// module reuses the same one-page pipeline harness.
pub(crate) fn lower_first_fn(src: &str) -> Body {
    lower_first_fn_with_interner(src).0
}

/// The block at the body's root: its statements and trailing expression.
/// `pub(crate)` for the [`super::match_lower`] test module (see above).
pub(crate) fn root_block(body: &Body) -> (&[Stmt], Option<ExprId>) {
    match &body.expr(body.root()).kind {
        ExprKind::Block { stmts, tail } => (stmts, *tail),
        other => panic!("body root should be a block, got {other:?}"),
    }
}

#[test]
fn lowers_literal_let_and_trailing_reference() {
    // `let x = 1; x` — a Let (binder + Int literal) then a trailing Ref to x.
    let body = lower_first_fn("mod M\nfn f() -> Int { let x = 1; x }\n");
    let (stmts, tail) = root_block(&body);
    assert_eq!(stmts.len(), 1);
    let StmtKind::Let { pattern, value, .. } = &stmts[0].kind else {
        panic!("expected a let, got {:?}", stmts[0].kind);
    };
    let value = *value;
    assert_eq!(
        pattern.kind,
        PatternKind::Binder(LocalId(0)),
        "let binds the first local through the shared pattern primitive",
    );
    assert_eq!(body.expr(value).kind, ExprKind::Lit(Lit::Int));
    let tail = tail.expect("a trailing expression");
    assert_eq!(
        body.expr(tail).kind,
        ExprKind::Ref(Resolution::Local(LocalId(0))),
        "trailing `x` resolves to the let binder",
    );
}

#[test]
fn lowers_call_with_a_literal_argument() {
    // `g(1)` — a call whose callee resolves to the module fn `g`.
    let body = lower_first_fn("mod M\nfn f() -> Int { g(1) }\n\nfn g(n: Int) -> Int { n }\n");
    let (_, tail) = root_block(&body);
    let ExprKind::Call { callee, args } = &body.expr(tail.expect("trailing call")).kind else {
        panic!("expected a call");
    };
    assert!(
        matches!(
            body.expr(*callee).kind,
            ExprKind::Ref(Resolution::Item(ItemRef::Fn(_)))
        ),
        "callee resolves to fn g",
    );
    assert_eq!(args.len(), 1);
    assert_eq!(body.expr(args[0]).kind, ExprKind::Lit(Lit::Int));
}

#[test]
fn parentheses_are_unwrapped() {
    // `(1)` lowers to the literal directly — no grouping node survives.
    let body = lower_first_fn("mod M\nfn f() -> Int { (1) }\n");
    let (_, tail) = root_block(&body);
    assert_eq!(
        body.expr(tail.expect("trailing expr")).kind,
        ExprKind::Lit(Lit::Int)
    );
}

#[test]
fn lowers_list_literal_elements() {
    // `[1, 2, 3]` lowers to `ExprKind::List` holding the three element
    // literals in order; the `::<…>` turbofish (when present) is not an
    // element and stays on the CST for the type stage.
    let body = lower_first_fn("mod M\nfn f() -> Int { [1, 2, 3] }\n");
    let (_, tail) = root_block(&body);
    let ExprKind::List { elements } = &body.expr(tail.expect("trailing list")).kind else {
        panic!("expected a list literal");
    };
    assert_eq!(elements.len(), 3);
    for e in elements {
        assert_eq!(body.expr(*e).kind, ExprKind::Lit(Lit::Int));
    }
}

#[test]
fn lowers_empty_list_literal() {
    // `[]` lowers to an `ExprKind::List` with no elements — no longer the
    // `Unsupported` placeholder it was before the literals slice.
    let body = lower_first_fn("mod M\nfn f() -> Int { [] }\n");
    let (_, tail) = root_block(&body);
    let ExprKind::List { elements } = &body.expr(tail.expect("trailing list")).kind else {
        panic!("expected a list literal");
    };
    assert!(elements.is_empty());
}

#[test]
fn unlowered_form_becomes_a_spanned_placeholder() {
    // `state` outside an actor is outside this pass's frame: it lowers to
    // Unsupported, but is still a real spanned node — nothing is silently
    // dropped. (`if`, then the lambda, were this test's example until each
    // lowered; the property under test is the placeholder, not the form
    // illustrating it.)
    let body = lower_first_fn("mod M\nfn f() -> Int { state }\n");
    let (_, tail) = root_block(&body);
    let tail = tail.expect("trailing `state`");
    assert_eq!(body.expr(tail).kind, ExprKind::Unsupported);
    assert!(body.expr(tail).span.start < body.expr(tail).span.end);
}

#[test]
fn lowers_a_lambda_with_its_parameter_binder() {
    // `(x: Int) => x` is a `Lambda` whose one parameter is the local its body
    // reads; the annotation stays in the CST for the checker.
    let body = lower_first_fn("mod M\nfn f() -> Int { (x: Int) => x }\n");
    let (_, tail) = root_block(&body);
    let ExprKind::Lambda {
        params,
        body: inner,
    } = &body.expr(tail.expect("lambda")).kind
    else {
        panic!("expected a lambda");
    };
    assert_eq!(params.len(), 1);
    assert_eq!(
        body.expr(*inner).kind,
        ExprKind::Ref(Resolution::Local(params[0].0))
    );
}

/// A desugared operator's `(method-name, receiver, args)` off `MethodCall` `id`.
fn desugared<'a>(
    body: &'a Body,
    interner: &'a Interner,
    id: ExprId,
) -> (&'a str, ExprId, &'a [ExprId]) {
    let ExprKind::MethodCall {
        method,
        receiver,
        args,
        ..
    } = &body.expr(id).kind
    else {
        panic!("expected MethodCall, got {:?}", body.expr(id).kind);
    };
    (interner.resolve(*method), *receiver, args)
}

#[test]
fn lowers_arithmetic_binary_op() {
    // `1 + 2` → data-last `add(receiver = 2, args = [1])`; no `BinaryOp` node.
    let (body, interner) = lower_first_fn_with_interner("mod M\nfn f() -> Int { 1 + 2 }\n");
    let (_, tail) = root_block(&body);
    let (m, recv, args) = desugared(&body, &interner, tail.expect("tail"));
    assert_eq!(m, "add");
    assert_eq!(body.expr(recv).kind, ExprKind::Lit(Lit::Int));
    assert_eq!(body.expr(args[0]).kind, ExprKind::Lit(Lit::Int));
}

#[test]
fn lowers_each_comparison_op() {
    for (op, expected) in [
        ("==", "equals"),
        ("!=", "not_equals"),
        ("<", "lt"),
        ("<=", "le"),
        (">", "gt"),
        (">=", "ge"),
    ] {
        let (body, interner) =
            lower_first_fn_with_interner(&format!("mod M\nfn f() -> Int {{ 1 {op} 2 }}\n"));
        let (_, tail) = root_block(&body);
        let (m, ..) = desugared(&body, &interner, tail.expect("tail"));
        assert_eq!(m, expected, "operator `{op}`");
    }
}

#[test]
fn lowers_unary_negation() {
    let (body, interner) = lower_first_fn_with_interner("mod M\nfn f() -> Int { -5 }\n");
    let (_, tail) = root_block(&body);
    let (m, recv, args) = desugared(&body, &interner, tail.expect("tail"));
    assert_eq!(m, "neg");
    assert!(args.is_empty());
    assert_eq!(body.expr(recv).kind, ExprKind::Lit(Lit::Int));
}

#[test]
fn every_node_carries_a_real_span() {
    // The projection invariant: every lowered node maps back to source.
    let body = lower_first_fn(
        "mod M\nfn f(a: Int) -> Int { let b = a; g(b) }\n\nfn g(n: Int) -> Int { n }\n",
    );
    assert!(
        body.iter().all(|e| e.span.start < e.span.end),
        "every HIR node must carry a non-empty source span",
    );
}

#[test]
fn lowers_member_access_to_field_access() {
    // `p.x` — a bare member access lowers to FieldAccess: the receiver is a
    // Ref to the param local, and the interned field name is `x`.
    let (body, interner) = lower_first_fn_with_interner("mod M\nfn f(p: Int) -> Int { p.x }\n");
    let (_, tail) = root_block(&body);
    let ExprKind::FieldAccess {
        receiver,
        field_name,
    } = body.expr(tail.expect("trailing member access")).kind
    else {
        panic!(
            "expected FieldAccess, got {:?}",
            body.expr(tail.unwrap()).kind
        );
    };
    assert_eq!(interner.resolve(field_name), "x", "field name is interned");
    assert_eq!(
        body.expr(receiver).kind,
        ExprKind::Ref(Resolution::Local(LocalId(0))),
        "receiver lowers to a Ref to the param local",
    );
}

#[test]
fn lowers_record_literal() {
    // `Point { x: 1, y: 2 }` lowers to `ExprKind::Record`: the head resolves
    // to the record type, and the two field initializers carry interned
    // names and literal values in source order.
    let (body, interner) = lower_first_fn_with_interner(
        "mod M\nrecord Point { x: Int, y: Int }\nfn f() -> Int { Point { x: 1, y: 2 } }\n",
    );
    let (_, tail) = root_block(&body);
    let ExprKind::Record { ty, fields } = &body.expr(tail.expect("trailing record")).kind else {
        panic!("expected a Record, got {:?}", body.expr(tail.unwrap()).kind);
    };
    assert!(
        matches!(ty, Some(Resolution::Item(ItemRef::Type(_)))),
        "head resolves to the record type, got {ty:?}",
    );
    assert_eq!(fields.len(), 2);
    assert_eq!(interner.resolve(fields[0].name), "x");
    assert_eq!(interner.resolve(fields[1].name), "y");
    assert_eq!(body.expr(fields[0].value).kind, ExprKind::Lit(Lit::Int));
}

#[test]
fn lowers_with_override() {
    // `p with { x: 3 }` lowers to `ExprKind::With`: the base is a Ref to the
    // local `p`, the value is a headless (anonymous) Record holding `x: 3`.
    let body = lower_first_fn(
        "mod M\nrecord Point { x: Int }\nfn f(p: Point) -> Point { p with { x: 3 } }\n",
    );
    let (_, tail) = root_block(&body);
    let ExprKind::With { base, value } = body.expr(tail.expect("trailing with")).kind else {
        panic!("expected a With, got {:?}", body.expr(tail.unwrap()).kind);
    };
    assert_eq!(
        body.expr(base).kind,
        ExprKind::Ref(Resolution::Local(LocalId(0))),
        "base is the param local",
    );
    let ExprKind::Record { ty, fields } = &body.expr(value).kind else {
        panic!("with value should be an anonymous Record");
    };
    assert!(ty.is_none(), "anonymous brace has no head type");
    assert_eq!(fields.len(), 1);
}

#[test]
fn lowers_with_projection() {
    // `Public {} with wide` lowers to `ExprKind::With`: the base is the
    // projection-target shell `Public {}` (a head Record with no fields),
    // the value is a Ref to the source local `wide`.
    let body = lower_first_fn(
        "mod M\nrecord Public { id: Int }\nrecord Wide { id: Int, extra: Int }\n\
         fn f(wide: Wide) -> Public { Public {} with wide }\n",
    );
    let (_, tail) = root_block(&body);
    let ExprKind::With { base, value } = body.expr(tail.expect("trailing with")).kind else {
        panic!("expected a With, got {:?}", body.expr(tail.unwrap()).kind);
    };
    let ExprKind::Record { ty, fields } = &body.expr(base).kind else {
        panic!("projection base should be a head Record shell");
    };
    assert!(
        matches!(ty, Some(Resolution::Item(ItemRef::Type(_)))),
        "projection target resolves to the record type",
    );
    assert!(
        fields.is_empty(),
        "the `Public {{}}` shell supplies no fields"
    );
    assert!(
        matches!(body.expr(value).kind, ExprKind::Ref(Resolution::Local(_))),
        "projection source is the `wide` local",
    );
}

#[test]
fn method_call_lowers_to_method_call_node() {
    // `p.f(1)` is the method-call form: it lowers to a `MethodCall` node
    // (TY5's surface), NOT a `Call` over a `FieldAccess` callee — a method
    // call never collapses into "field-access used as a callee". The
    // receiver is the param local, the method name is interned, and the one
    // argument is carried.
    let (body, interner) = lower_first_fn_with_interner("mod M\nfn f(p: Int) -> Int { p.f(1) }\n");
    let (_, tail) = root_block(&body);
    let ExprKind::MethodCall {
        receiver,
        method,
        method_span,
        args,
    } = &body.expr(tail.expect("trailing method call")).kind
    else {
        panic!(
            "expected MethodCall, got {:?}",
            body.expr(tail.unwrap()).kind
        );
    };
    assert_eq!(interner.resolve(*method), "f", "method name is interned");
    assert_eq!(
        body.expr(*receiver).kind,
        ExprKind::Ref(Resolution::Local(LocalId(0))),
        "receiver lowers to a Ref to the param local",
    );
    assert!(
        method_span.start < method_span.end,
        "the method name carries a real source span",
    );
    assert_eq!(args.len(), 1);
}

/// A fake exotic-literal matcher — claims `#` + 6 hex digits (no harness),
/// enough to drive the lexer to emit a `TypedLit` the lowering must resolve.
struct HashSixHex;
impl ck_lex::LiteralMatcher for HashSixHex {
    fn try_match(&self, src: &str, start: usize) -> Option<ck_lex::LiteralMatch> {
        let b = src.as_bytes();
        (b.get(start) == Some(&b'#')
            && b.len() >= start + 7
            && b[start + 1..start + 7].iter().all(u8::is_ascii_hexdigit))
        .then_some(ck_lex::LiteralMatch { len: 7, claim: 0 })
    }
}

/// An exotic literal self-types via `lower_body_typed`: the `TypedLit` token
/// span maps to the claim's `TypeId`, lowering to `Lit::Typed(tid)` — while
/// the content-free `lower_body` leaves it fail-soft `Unsupported`.
#[test]
fn typed_literal_lowers_to_lit_typed_via_map() {
    let src = "mod M\nfn f() { #12abEF }\n";
    let file = FileId(0);
    let lexed = ck_lex::lex_with_matcher(file, src, &HashSixHex);
    assert_eq!(lexed.typed_literals.len(), 1, "one claimed literal");
    let span = lexed.typed_literals[0].span;
    let mut interner = Interner::new();
    let linked = link_project(
        [ModuleFile {
            tree: &parse(file, lexed.clone()).tree,
            src,
            role: FileRole::Impl,
        }],
        &mut interner,
    );
    let parsed = parse(file, lexed);
    let (_, scope) = linked.modules.iter().next().expect("one module");
    let resolved = resolve_module_bodies(
        &parsed.tree,
        src,
        scope,
        &linked.modules,
        &ProjectEffectTable::default(),
        &mut interner,
    );
    let body_node = child_nodes(&parsed.tree)
        .find_map(|n| match DeclHead::from_node(n) {
            Some(DeclHead::Fn(f)) => f.body(),
            _ => None,
        })
        .expect("a fn body block");
    // With the claim's type registered, the literal self-types to it and carries
    // its `from_literal`-folded representation word (slice 8d-i·b).
    let tid = TypeId(0);
    let bits = 0x12_ab_ef_i64;
    let map = HashMap::from([(span, (tid, bits))]);
    let typed = lower_body_typed(body_node, &resolved.bodies[0], src, &mut interner, &map);
    let (_, tail) = root_block(&typed);
    assert_eq!(
        typed.expr(tail.expect("trailing typed literal")).kind,
        ExprKind::Lit(Lit::Typed(tid, bits)),
    );
    // Without the map (an unregistered claim), it fail-softs to Unsupported.
    let bare = lower_body(body_node, &resolved.bodies[0], src, &mut interner);
    let (_, bare_tail) = root_block(&bare);
    assert_eq!(bare.expr(bare_tail.unwrap()).kind, ExprKind::Unsupported);
}
