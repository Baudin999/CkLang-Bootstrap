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
fn eq_without_intrinsic_emits_e0119() {
    // A `=` after a fn signature opens an intrinsic body; anything other than
    // the `intrinsic` keyword following it is E0119 (there is no `fn f() = expr`).
    let out = parse_str("mod M\nfn read() -> Int = 5\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0119"), "codes={codes:?}");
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
