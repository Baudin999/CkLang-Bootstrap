//! `FnDecl` production tests (slice 7).

use super::*;
use ck_lex::SyntaxKind;

#[test]
fn fn_zero_args_parses_cleanly() {
    let out = parse_str("mod M\nfn noop() {}\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let f = find_first(&out.tree, SyntaxKind::FnDecl).expect("FnDecl");
    let params = find_first(f, SyntaxKind::ParamList).expect("ParamList");
    let p: usize = params
        .children
        .iter()
        .filter(|c| matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::Param))
        .count();
    assert_eq!(p, 0);
    assert!(find_first(f, SyntaxKind::Block).is_some());
    assert!(find_first(f, SyntaxKind::ReturnType).is_none());
    assert!(find_first(f, SyntaxKind::EffectClause).is_none());
}

#[test]
fn fn_with_params_parses() {
    let out = parse_str("mod M\nfn add(x: Int, y: Int) {}\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let f = find_first(&out.tree, SyntaxKind::FnDecl).expect("FnDecl");
    let plist = find_first(f, SyntaxKind::ParamList).expect("ParamList");
    let params: Vec<_> = plist
        .children
        .iter()
        .filter_map(|c| match c {
            ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::Param => Some(n),
            _ => None,
        })
        .collect();
    assert_eq!(params.len(), 2);
    for p in &params {
        assert!(find_first(p, SyntaxKind::TypeExpr).is_some());
    }
}

#[test]
fn fn_with_generics_and_return_parses() {
    let out = parse_str("mod M\nfn id<T>(x: T) -> T {}\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let f = find_first(&out.tree, SyntaxKind::FnDecl).expect("FnDecl");
    assert!(find_first(f, SyntaxKind::GenericParams).is_some());
    let ret = find_first(f, SyntaxKind::ReturnType).expect("ReturnType");
    assert!(find_first(ret, SyntaxKind::TypeExpr).is_some());
}

#[test]
fn fn_with_effect_clause_parses() {
    let out = parse_str("mod M\nfn save(line: String) -> Unit effect File, Time {}\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let f = find_first(&out.tree, SyntaxKind::FnDecl).expect("FnDecl");
    let eff = find_first(f, SyntaxKind::EffectClause).expect("EffectClause");
    // Two effect names, comma-separated. We assert via the underlying
    // Ident token count under EffectClause.
    let idents: usize = eff
        .children
        .iter()
        .filter(|c| matches!(c, ck_syntax::SyntaxChild::Token(t) if t.kind == SyntaxKind::Ident))
        .count();
    assert_eq!(idents, 2);
}

#[test]
fn fn_body_balances_nested_braces() {
    // The slice-7 placeholder body must brace-balance: an inner block
    // (or struct-literal-like brace pair) belongs to the body, and the
    // outer `}` closes the function, not the inner one. The next `fn`
    // must still parse cleanly.
    let out = parse_str("mod M\nfn a() { { 1 } }\nfn b() {}\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let fns: Vec<_> = out
        .tree
        .children
        .iter()
        .filter_map(|c| match c {
            ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::FnDecl => Some(n),
            _ => None,
        })
        .collect();
    assert_eq!(fns.len(), 2);
}

#[test]
fn fn_missing_name_emits_e0029() {
    let out = parse_str("mod M\nfn () {}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0029"), "codes={codes:?}");
}

#[test]
fn fn_missing_open_paren_emits_e0030() {
    // Recovery: a following `fn` decl must still parse.
    let out = parse_str("mod M\nfn foo\nfn bar() {}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0030"), "codes={codes:?}");
    let fns: usize = out
        .tree
        .children
        .iter()
        .filter(|c| matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::FnDecl))
        .count();
    assert_eq!(fns, 2);
}

#[test]
fn fn_param_missing_colon_emits_e0032() {
    let out = parse_str("mod M\nfn foo(x Int) {}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0032"), "codes={codes:?}");
}

#[test]
fn fn_param_list_stray_token_emits_e0031() {
    let out = parse_str("mod M\nfn foo(42, x: Int) {}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0031"), "codes={codes:?}");
    // Recovery: the named param after the stray still surfaces.
    let f = find_first(&out.tree, SyntaxKind::FnDecl).expect("FnDecl");
    let plist = find_first(f, SyntaxKind::ParamList).expect("ParamList");
    let params: usize = plist
        .children
        .iter()
        .filter(|c| matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::Param))
        .count();
    assert!(params >= 1, "expected at least one Param after recovery");
}

#[test]
fn module_fn_may_be_bodyless() {
    // A module-level `fn` with no `{ … }` body is an abstract declaration
    // (an intrinsic / operation signature) — accepted with no diagnostic.
    // The following `fn bar() {}` is a sibling top-level item, not the
    // missing body of `foo`.
    let out = parse_str("mod M\nfn foo() -> Int\nfn bar() {}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(
        !codes.contains(&"E0035"),
        "bodyless module fn must not emit E0035; codes={codes:?}"
    );
}

#[test]
fn impl_method_missing_body_emits_e0035() {
    // A bodyless `fn` is *not* accepted inside an `impl` block: an impl
    // method is an implementation and must carry a body.
    let out = parse_str("mod M\nimpl Foo {\n  fn m() -> Int\n}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0035"), "codes={codes:?}");
}

#[test]
fn module_fn_intrinsic_body_parses() {
    // `= intrinsic` is a module-level body form: an `IntrinsicBody` node and
    // no `Block`. (The registry membership check is a resolve-stage concern,
    // E0309 — not the parser's, so no diagnostic here.)
    let out = parse_str("mod M\nfn read() -> Int = intrinsic\nfn bar() {}\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let f = find_first(&out.tree, SyntaxKind::FnDecl).expect("FnDecl");
    assert!(find_first(f, SyntaxKind::IntrinsicBody).is_some());
    assert!(find_first(f, SyntaxKind::Block).is_none());
}

#[test]
fn bodyless_fn_is_distinct_from_intrinsic() {
    // A bodyless (abstract) `fn` carries *neither* a `Block` nor an
    // `IntrinsicBody` — the two body meanings stay distinct CST shapes.
    let out = parse_str("mod M\nfn foo() -> Int\nfn bar() {}\n");
    let f = find_first(&out.tree, SyntaxKind::FnDecl).expect("FnDecl");
    assert!(find_first(f, SyntaxKind::IntrinsicBody).is_none());
    assert!(find_first(f, SyntaxKind::Block).is_none());
}

#[test]
fn impl_method_intrinsic_body_emits_e0035() {
    // `= intrinsic` is rejected inside an `impl` block via the same E0035 path
    // that rejects a missing body: a floor intrinsic is a module-level form.
    let out = parse_str("mod M\nimpl Foo {\n  fn m() -> Int = intrinsic\n}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0035"), "codes={codes:?}");
}

#[test]
fn impl_method_eq_expr_body_parses_cleanly() {
    // Owner ruling 2026-07-17 (plan_traits.md §2): `= expr` is a real fn
    // body, so it is legal in `impl` position exactly like a `{ … }` block
    // is — no E0035. This inverts the pre-ruling shape where the `Eq` arm
    // rejected every `= …` form inside impl unconditionally.
    let out = parse_str("mod M\nimpl Foo {\n  fn m() -> Int = 5\n}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(
        !codes.contains(&"E0035"),
        "= expr body in impl must not emit E0035; codes={codes:?}"
    );
    let f = find_first(&out.tree, SyntaxKind::FnDecl).expect("FnDecl");
    assert!(find_first(f, SyntaxKind::ExprBody).is_some());
    assert!(find_first(f, SyntaxKind::Block).is_none());
}

#[test]
fn actor_method_eq_expr_body_parses_cleanly() {
    // Same ruling, `actor` position (also `allow_bodyless: false`).
    let out = parse_str("mod M\nactor A {\n  fn m() -> Int = 5\n}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(
        !codes.contains(&"E0035"),
        "= expr body in actor must not emit E0035; codes={codes:?}"
    );
}

#[test]
fn eq_general_expr_body_parses() {
    // `= expr` is the general expression body form (owner 2026-07-11): a `=`
    // after a fn signature followed by anything other than `intrinsic` opens an
    // `ExprBody` wrapping the body expression — no `Block`, no `IntrinsicBody`,
    // and no E0119 (the old "there is no `fn f() = expr`" rule is retired).
    let out = parse_str("mod M\nfn read() -> Int = 5\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let f = find_first(&out.tree, SyntaxKind::FnDecl).expect("FnDecl");
    assert!(find_first(f, SyntaxKind::ExprBody).is_some());
    assert!(find_first(f, SyntaxKind::IntrinsicBody).is_none());
    assert!(find_first(f, SyntaxKind::Block).is_none());
}

#[test]
fn eq_expr_body_with_where_clause_parses() {
    // The full shape `fn f(params) -> R where … = expr`: the enumerated `where`
    // clause (landed prior) precedes the `= expr` body, and both coexist.
    let out = parse_str("mod M\nfn cap<T>(t: T) -> Int where T is A or B = 0\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let f = find_first(&out.tree, SyntaxKind::FnDecl).expect("FnDecl");
    assert!(find_first(f, SyntaxKind::WhereClause).is_some());
    assert!(find_first(f, SyntaxKind::ExprBody).is_some());
}

#[test]
fn eq_expr_body_is_a_full_expression() {
    // The `= expr` body is a full expression, not just a literal — a call with
    // a tuple argument parses as the body, exercising the Pratt parser inside.
    let out = parse_str("mod M\nfn f() -> Int = g(1, 2)\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let f = find_first(&out.tree, SyntaxKind::FnDecl).expect("FnDecl");
    let body = find_first(f, SyntaxKind::ExprBody).expect("ExprBody");
    assert!(find_first(body, SyntaxKind::CallExpr).is_some());
}

#[test]
fn expr_body_is_returned_by_the_body_accessor() {
    // The linchpin that makes the `= expr` form type-check against `R` and lower
    // as the body for free: `FnDecl::body()` returns the `= expr` inner
    // expression (not the `ExprBody` wrapper), so the resolver / type-checker /
    // lowerer — which all consume `body()` and check the body root against `R` —
    // treat `= expr` exactly like a block body's trailing expression. A block
    // body still returns its `Block`, and an `= intrinsic` body returns `None`.
    let out = parse_str("mod M\nfn f() -> Int = 5\n");
    let f = find_first(&out.tree, SyntaxKind::FnDecl).expect("FnDecl");
    let view = fn_view(f);
    let body = view.body().expect("= expr body is returned by body()");
    assert_eq!(
        body.kind,
        SyntaxKind::Literal,
        "body() returns the inner expr"
    );
    assert!(!view.is_intrinsic());

    // A block body: body() is the Block.
    let out = parse_str("mod M\nfn g() -> Int { 5 }\n");
    let g = fn_view(find_first(&out.tree, SyntaxKind::FnDecl).expect("FnDecl"));
    assert_eq!(g.body().expect("block body").kind, SyntaxKind::Block);

    // An `= intrinsic` body: body() is None, is_intrinsic() true.
    let out = parse_str("mod M\nfn h() -> Int = intrinsic\n");
    let h = fn_view(find_first(&out.tree, SyntaxKind::FnDecl).expect("FnDecl"));
    assert!(h.body().is_none());
    assert!(h.is_intrinsic());
}

// -- FS5.2 `rec<N>` recursion-depth marker ------------------------------------

/// Project a `FnDecl` CST node through the public `DeclHead` view.
fn fn_view(node: &SyntaxNode) -> ck_syntax::FnDecl<'_> {
    match ck_syntax::DeclHead::from_node(node) {
        Some(ck_syntax::DeclHead::Fn(d)) => d,
        _ => panic!("node is not a FnDecl"),
    }
}

#[test]
fn fn_rec_bound_parses_between_fn_and_name() {
    // `fn rec<10> fib(...)` — the marker is a RecBound node BEFORE the name; the
    // name Ident and the params still parse.
    let src = "mod M\nfn rec<10> fib(n: Int) -> Int { n }\n";
    let out = parse_str(src);
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let f = find_first(&out.tree, SyntaxKind::FnDecl).expect("FnDecl");
    let rb = find_first(f, SyntaxKind::RecBound).expect("RecBound");
    // The depth literal is an IntLit token inside the RecBound.
    let ints: usize = rb
        .children
        .iter()
        .filter(|c| matches!(c, ck_syntax::SyntaxChild::Token(t) if t.kind == SyntaxKind::IntLit))
        .count();
    assert_eq!(ints, 1, "one depth literal");
    // The name accessor still finds `fib` — RecBound is a node, so its tokens are
    // not direct Ident children of FnDecl.
    let decl = fn_view(f);
    assert_eq!(decl.name().expect("name token").text(src), "fib");
    // Byte-complete.
    assert_eq!(covered_bytes(&out.tree), src.len());
}

#[test]
fn fn_rec_depth_accessor_reads_n() {
    let src = "mod M\nfn rec<10> fib(n: Int) -> Int { n }\n";
    let out = parse_str(src);
    let f = find_first(&out.tree, SyntaxKind::FnDecl).expect("FnDecl");
    let decl = fn_view(f);
    assert_eq!(decl.recursion_depth(src), Some(10));
    assert!(decl.rec_keyword_span().is_some());
}

#[test]
fn fn_rec_zero_is_a_valid_bound() {
    let src = "mod M\nfn rec<0> f() { f() }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    let f = find_first(&out.tree, SyntaxKind::FnDecl).expect("FnDecl");
    let decl = fn_view(f);
    assert_eq!(decl.recursion_depth(src), Some(0));
}

#[test]
fn fn_rec_large_n_parses() {
    let src = "mod M\nfn rec<65535> f() { f() }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    let f = find_first(&out.tree, SyntaxKind::FnDecl).expect("FnDecl");
    let decl = fn_view(f);
    assert_eq!(decl.recursion_depth(src), Some(65535));
}

#[test]
fn plain_fn_has_no_recursion_depth() {
    let src = "mod M\nfn f() -> Int { 0 }\n";
    let out = parse_str(src);
    let f = find_first(&out.tree, SyntaxKind::FnDecl).expect("FnDecl");
    assert!(find_first(f, SyntaxKind::RecBound).is_none());
    let decl = fn_view(f);
    assert_eq!(decl.recursion_depth(src), None);
    assert!(decl.rec_keyword_span().is_none());
}

#[test]
fn fn_rec_missing_open_angle_emits_e0120() {
    let out = parse_str("mod M\nfn rec 10> f() {}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0120"), "codes={codes:?}");
}

#[test]
fn fn_rec_missing_depth_literal_emits_e0121() {
    let out = parse_str("mod M\nfn rec<> f() {}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0121"), "codes={codes:?}");
}

#[test]
fn fn_rec_non_integer_depth_emits_e0121() {
    let out = parse_str("mod M\nfn rec<abc> f() {}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0121"), "codes={codes:?}");
}

#[test]
fn fn_rec_missing_close_angle_emits_e0122() {
    let out = parse_str("mod M\nfn rec<10 f() {}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0122"), "codes={codes:?}");
}

#[test]
fn fn_unterminated_body_emits_e0036() {
    // Body opens with `{` but never closes. Slice 11 emits E0036 from
    // `parse_block` whether the failure is EOF-before-close or
    // trailing-junk-before-close; either path satisfies the contract.
    let out = parse_str("mod M\nfn foo() {\n  1\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0036"), "codes={codes:?}");
}

#[test]
fn fn_tree_is_byte_complete() {
    // Body is now a real expression (`x + y`) rather than the slice-7
    // placeholder's `let x = 1` — `let` is not a keyword yet (statement
    // forms arrive in slice 12), so what was raw-token junk before now
    // has to be a value expression for the diagnostic count to stay at
    // zero. The byte-completeness contract is unchanged.
    let src = "mod M\nfn save(line: String) -> Unit effect File, Time {\n  line.bytes()\n}\n";
    let out = parse_str(src);
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let covered = covered_bytes(&out.tree);
    assert_eq!(covered, src.len());
}

/// `docs/05-control.md`, "A type may name an earlier parameter": `a.size` in a
/// value slot is one `GenericValueExpr` atom, `Ident Dot Ident`, and nests
/// under arithmetic like any operand. It used to stop at the `.` with E0020.
#[test]
fn an_earlier_parameters_size_parses_in_a_value_slot() {
    let src = "mod M\nfn f(a: List<Int>, b: List<Int, a.size + 1>) -> List<Int, a.size> {}\n";
    let out = parse_str(src);
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let ret = find_first(&out.tree, SyntaxKind::ReturnType).expect("ReturnType");
    let atom = find_first(ret, SyntaxKind::GenericValueExpr).expect("projection atom");
    assert!(ck_syntax::value_slot_projection(atom).is_some());
    assert_eq!(covered_bytes(&out.tree), src.len());
}

/// `docs/12-init.md`: a qualified const record's field, `Project::measured.myfile`,
/// is one value atom, `Ident :: Ident . Ident`. It used to stop at the `.`
/// with E0020. It is no parameter projection, so `value_slot_projection`
/// leaves it to the const fold.
#[test]
fn a_qualified_const_field_parses_in_a_value_slot() {
    let src = "mod M\nfn f() -> List<byte, Project::measured.myfile> {}\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    let ret = find_first(&out.tree, SyntaxKind::ReturnType).expect("ReturnType");
    let atom = find_first(ret, SyntaxKind::GenericValueExpr).expect("field atom");
    assert!(ck_syntax::is_projection_atom(atom));
    assert!(ck_syntax::value_slot_projection(atom).is_none());
    assert_eq!(covered_bytes(&out.tree), src.len());
}
