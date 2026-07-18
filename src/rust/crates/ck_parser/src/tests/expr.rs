//! Slice-10 Pratt expression parser tests.
//!
//! Covers each primary form, the postfix loop, the binary precedence
//! / associativity table, and every diagnostic code introduced in this
//! slice (E0047..E0052). Round-trip and byte-completeness checks live
//! in `tests/mod.rs` (`parsed_cst_round_trips_to_input`) alongside the
//! other slice round-trips.

use super::*;
use crate::expr::parse_expression;
use ck_lex::SyntaxKind;

fn parse_expr_str(src: &str) -> ParseOutput {
    parse_expression(FileId(0), lex(FileId(0), src))
}

fn first_expr_child(out: &ParseOutput) -> &SyntaxNode {
    // The synthetic SourceFile wraps the expression; the first node
    // child is the parsed expression (or an Error node if recovery
    // fired at the top level).
    for child in &out.tree.children {
        if let ck_syntax::SyntaxChild::Node(n) = child {
            return n;
        }
    }
    panic!("no expression node under SourceFile");
}

fn codes(out: &ParseOutput) -> Vec<&'static str> {
    out.diagnostics.iter().map(|d| d.code).collect()
}

// -- Primary forms ----------------------------------------------------

#[test]
fn literal_int_parses_as_literal() {
    let out = parse_expr_str("42");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let lit = first_expr_child(&out);
    assert_eq!(lit.kind, SyntaxKind::Literal);
}

#[test]
fn literal_kinds_each_wrap_in_literal_node() {
    for src in ["42", "3.14", "\"hi\"", "'x'", "true", "false"] {
        let out = parse_expr_str(src);
        assert!(
            out.diagnostics.is_empty(),
            "src={src:?} diags={:?}",
            out.diagnostics
        );
        let lit = first_expr_child(&out);
        assert_eq!(lit.kind, SyntaxKind::Literal, "src={src:?}");
    }
}

#[test]
fn bare_ident_parses_as_single_segment_path() {
    let out = parse_expr_str("foo");
    assert!(out.diagnostics.is_empty());
    let path = first_expr_child(&out);
    assert_eq!(path.kind, SyntaxKind::PathExpr);
    let idents: usize = path
        .children
        .iter()
        .filter(|c| matches!(c, ck_syntax::SyntaxChild::Token(t) if t.kind == SyntaxKind::Ident))
        .count();
    assert_eq!(idents, 1);
}

#[test]
fn multi_segment_path_parses() {
    let out = parse_expr_str("Foo::Bar::baz");
    assert!(out.diagnostics.is_empty());
    let path = first_expr_child(&out);
    assert_eq!(path.kind, SyntaxKind::PathExpr);
    let idents: usize = path
        .children
        .iter()
        .filter(|c| matches!(c, ck_syntax::SyntaxChild::Token(t) if t.kind == SyntaxKind::Ident))
        .count();
    assert_eq!(idents, 3);
}

#[test]
fn paren_expr_wraps_inner_expression() {
    let out = parse_expr_str("(1 + 2)");
    assert!(out.diagnostics.is_empty());
    let paren = first_expr_child(&out);
    assert_eq!(paren.kind, SyntaxKind::ParenExpr);
    assert!(find_first(paren, SyntaxKind::BinaryExpr).is_some());
}

#[test]
fn unary_minus_on_literal_parses() {
    let out = parse_expr_str("-5");
    assert!(out.diagnostics.is_empty());
    let un = first_expr_child(&out);
    assert_eq!(un.kind, SyntaxKind::UnaryExpr);
    assert!(find_first(un, SyntaxKind::Literal).is_some());
}

// -- Postfix ----------------------------------------------------------

#[test]
fn call_no_args_parses() {
    let out = parse_expr_str("f()");
    assert!(out.diagnostics.is_empty());
    let call = first_expr_child(&out);
    assert_eq!(call.kind, SyntaxKind::CallExpr);
    let args = find_first(call, SyntaxKind::ArgList).expect("ArgList");
    let exprs: usize = args
        .children
        .iter()
        .filter(|c| matches!(c, ck_syntax::SyntaxChild::Node(n) if !matches!(n.kind, SyntaxKind::Error)))
        .count();
    assert_eq!(exprs, 0);
}

#[test]
fn call_with_args_parses() {
    let out = parse_expr_str("f(1, 2, 3)");
    assert!(out.diagnostics.is_empty());
    let call = first_expr_child(&out);
    assert_eq!(call.kind, SyntaxKind::CallExpr);
    let args = find_first(call, SyntaxKind::ArgList).expect("ArgList");
    let lits: usize = args
        .children
        .iter()
        .filter(|c| matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::Literal))
        .count();
    assert_eq!(lits, 3);
}

#[test]
fn call_with_trailing_comma_parses() {
    let out = parse_expr_str("f(1, 2,)");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
}

#[test]
fn member_access_parses() {
    let out = parse_expr_str("foo.bar");
    assert!(out.diagnostics.is_empty());
    let m = first_expr_child(&out);
    assert_eq!(m.kind, SyntaxKind::MemberExpr);
    assert!(find_first(m, SyntaxKind::PathExpr).is_some());
}

#[test]
fn chained_member_left_folds() {
    // a.b.c → MemberExpr(MemberExpr(a, b), c).
    let out = parse_expr_str("a.b.c");
    assert!(out.diagnostics.is_empty());
    let outer = first_expr_child(&out);
    assert_eq!(outer.kind, SyntaxKind::MemberExpr);
    let inner = direct_child(outer, SyntaxKind::MemberExpr).expect("inner MemberExpr");
    assert!(find_first(inner, SyntaxKind::PathExpr).is_some());
}

#[test]
fn method_call_is_call_over_member() {
    // foo.bar() → CallExpr(MemberExpr(foo, bar)).
    let out = parse_expr_str("foo.bar()");
    assert!(out.diagnostics.is_empty());
    let call = first_expr_child(&out);
    assert_eq!(call.kind, SyntaxKind::CallExpr);
    let member = direct_child(call, SyntaxKind::MemberExpr).expect("MemberExpr callee");
    assert!(find_first(member, SyntaxKind::PathExpr).is_some());
}

#[test]
fn method_call_named_not_parses_as_identifier_selector() {
    // `not` is contextual in name position (owner 2026-07-18): `x.not()`
    // reads `not` as the method selector — re-tagged `Ident` in the CST,
    // never the prefix `Not` keyword token — so it desugars to `Not::not(x)`.
    let out = parse_expr_str("x.not()");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let call = first_expr_child(&out);
    assert_eq!(call.kind, SyntaxKind::CallExpr);
    let member = direct_child(call, SyntaxKind::MemberExpr).expect("MemberExpr callee");
    // The MemberExpr's direct tokens are `.` + the selector; the selector
    // must be `Ident`, and no `Not` keyword token may appear.
    let toks = token_kinds(member);
    assert!(toks.contains(&SyntaxKind::Ident), "tokens={toks:?}");
    assert!(!toks.contains(&SyntaxKind::Not), "tokens={toks:?}");
}

#[test]
fn prefix_not_still_keyword_after_name_position_ruling() {
    // Negative case for the 2026-07-18 ruling: `not` stays the hard keyword
    // in expression position — `not x` is a `UnaryExpr` carrying the `Not`
    // token, unchanged by the contextual-name acceptance in fn/method slots.
    let out = parse_expr_str("not x");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let expr = first_expr_child(&out);
    assert_eq!(expr.kind, SyntaxKind::UnaryExpr);
    assert!(token_kinds(expr).contains(&SyntaxKind::Not));
    // And it is NOT re-tagged as an identifier here.
    assert!(!token_kinds(expr).contains(&SyntaxKind::Ident));
}

#[test]
fn path_then_call_parses() {
    let out = parse_expr_str("Foo::Bar(x)");
    assert!(out.diagnostics.is_empty());
    let call = first_expr_child(&out);
    assert_eq!(call.kind, SyntaxKind::CallExpr);
    let path = find_first(call, SyntaxKind::PathExpr).expect("PathExpr callee");
    let idents: usize = path
        .children
        .iter()
        .filter(|c| matches!(c, ck_syntax::SyntaxChild::Token(t) if t.kind == SyntaxKind::Ident))
        .count();
    assert_eq!(idents, 2);
}

// -- Precedence + associativity --------------------------------------

#[test]
fn mul_binds_tighter_than_add() {
    // 1 + 2 * 3 → BinaryExpr(+, 1, BinaryExpr(*, 2, 3)).
    // Structural check: the outer BinaryExpr's op token is `+`, and one
    // of its children is a BinaryExpr whose op is `*`.
    let out = parse_expr_str("1 + 2 * 3");
    assert!(out.diagnostics.is_empty());
    let outer = first_expr_child(&out);
    assert_eq!(outer.kind, SyntaxKind::BinaryExpr);
    assert!(token_kinds(outer).contains(&SyntaxKind::Plus));
    let inner = direct_child(outer, SyntaxKind::BinaryExpr).expect("inner BinaryExpr");
    assert!(token_kinds(inner).contains(&SyntaxKind::Star));
}

#[test]
fn same_precedence_chain_is_a_parse_error_no_associativity() {
    // No associativity is universal (`plan_operators.md` §2): a same-precedence
    // chain does not parse — `1 - 2 - 3` (both `-` at precedence 9) requires
    // explicit parentheses. The first `1 - 2` folds, then the second `-` at the
    // same precedence is refused with E0146.
    let out = parse_expr_str("1 - 2 - 3");
    assert!(
        out.diagnostics.iter().any(|d| d.code == "E0146"),
        "expected the parentheses-required error E0146, got {:?}",
        out.diagnostics
    );
}

#[test]
fn parenthesised_same_precedence_chain_parses() {
    // The migration form — `(1 - 2) - 3` — parses cleanly into
    // BinaryExpr(-, BinaryExpr(-, 1, 2), 3): the parentheses force the grouping
    // that associativity used to imply.
    let out = parse_expr_str("(1 - 2) - 3");
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    let outer = first_expr_child(&out);
    assert_eq!(outer.kind, SyntaxKind::BinaryExpr);
}

#[test]
fn unary_binds_tighter_than_mul() {
    // -a * b → BinaryExpr(*, UnaryExpr(-, a), b).
    let out = parse_expr_str("-a * b");
    assert!(out.diagnostics.is_empty());
    let outer = first_expr_child(&out);
    assert_eq!(outer.kind, SyntaxKind::BinaryExpr);
    assert!(find_first(outer, SyntaxKind::UnaryExpr).is_some());
}

#[test]
fn value_logical_and_looser_than_comparison() {
    // B6a: `a == b && c == d` → BinaryExpr(&&, BinaryExpr(==,..), BinaryExpr(==,..)).
    let out = parse_expr_str("a == b && c == d");
    assert!(out.diagnostics.is_empty());
    let outer = first_expr_child(&out);
    assert_eq!(outer.kind, SyntaxKind::BinaryExpr);
    assert!(token_kinds(outer).contains(&SyntaxKind::AmpAmp));
    let inners: usize = outer
        .children
        .iter()
        .filter(
            |c| matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::BinaryExpr),
        )
        .count();
    assert_eq!(inners, 2, "both operands of `&&` are the `==` comparisons");
}

#[test]
fn value_logical_and_binds_tighter_than_or() {
    // B6a: `a || b && c` → BinaryExpr(||, a, BinaryExpr(&&, b, c)).
    let out = parse_expr_str("a || b && c");
    assert!(out.diagnostics.is_empty());
    let outer = first_expr_child(&out);
    assert_eq!(outer.kind, SyntaxKind::BinaryExpr);
    assert!(token_kinds(outer).contains(&SyntaxKind::PipePipe));
    let inner = direct_child(outer, SyntaxKind::BinaryExpr).expect("inner `&&`");
    assert!(token_kinds(inner).contains(&SyntaxKind::AmpAmp));
}

#[test]
fn value_logical_not_is_prefix_unary_tighter_than_comparison() {
    // B6a: `!a == b` → BinaryExpr(==, UnaryExpr(!, a), b).
    let out = parse_expr_str("!a == b");
    assert!(out.diagnostics.is_empty());
    let outer = first_expr_child(&out);
    assert_eq!(outer.kind, SyntaxKind::BinaryExpr);
    assert!(token_kinds(outer).contains(&SyntaxKind::EqEq));
    let unary = direct_child(outer, SyntaxKind::UnaryExpr).expect("prefix `!`");
    assert!(token_kinds(unary).contains(&SyntaxKind::Bang));
}

#[test]
fn comparison_lower_than_add() {
    // a + b < c + d → BinaryExpr(<, BinaryExpr(+, a, b), BinaryExpr(+, c, d)).
    let out = parse_expr_str("a + b < c + d");
    assert!(out.diagnostics.is_empty());
    let outer = first_expr_child(&out);
    assert_eq!(outer.kind, SyntaxKind::BinaryExpr);
    assert!(token_kinds(outer).contains(&SyntaxKind::LAngle));
    let inners: usize = outer
        .children
        .iter()
        .filter(
            |c| matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::BinaryExpr),
        )
        .count();
    assert_eq!(inners, 2);
}

#[test]
fn equality_lowest_in_table() {
    // 1 + 2 == 3 + 4 → BinaryExpr(==, ...).
    let out = parse_expr_str("1 + 2 == 3 + 4");
    assert!(out.diagnostics.is_empty());
    let outer = first_expr_child(&out);
    assert_eq!(outer.kind, SyntaxKind::BinaryExpr);
    assert!(token_kinds(outer).contains(&SyntaxKind::EqEq));
}

#[test]
fn percent_is_multiplicative() {
    // 1 + 2 % 3 → BinaryExpr(+, 1, BinaryExpr(%, 2, 3)).
    let out = parse_expr_str("1 + 2 % 3");
    assert!(out.diagnostics.is_empty());
    let outer = first_expr_child(&out);
    assert!(token_kinds(outer).contains(&SyntaxKind::Plus));
    let inner = direct_child(outer, SyntaxKind::BinaryExpr).expect("inner BinaryExpr");
    assert!(token_kinds(inner).contains(&SyntaxKind::Percent));
}

// -- Type-algebra value-position operators (locked 2026-06-03) -------
//
// `and` / `or` / `not` / `is` / `is not` parse cleanly now; E0047 is
// retired. See `docs/impl/03-parser.md#boolean-keyword-algebra-value-position-precedence-locked-2026-06-03`.

#[test]
fn logical_and_parses_as_binary_expr() {
    let out = parse_expr_str("a and b");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let expr = first_expr_child(&out);
    assert_eq!(expr.kind, SyntaxKind::BinaryExpr);
    assert!(token_kinds(expr).contains(&SyntaxKind::And));
}

#[test]
fn logical_or_parses_as_binary_expr() {
    let out = parse_expr_str("a or b");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let expr = first_expr_child(&out);
    assert_eq!(expr.kind, SyntaxKind::BinaryExpr);
    assert!(token_kinds(expr).contains(&SyntaxKind::Or));
}

#[test]
fn type_test_is_parses_as_type_test_expr() {
    let out = parse_expr_str("a is String");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let expr = first_expr_child(&out);
    assert_eq!(expr.kind, SyntaxKind::TypeTestExpr);
    // The right operand is a single `TypeExpr`, not a value expression.
    assert!(find_first(expr, SyntaxKind::TypeExpr).is_some());
    // No `not` token on the affirmative form.
    assert!(!token_kinds(expr).contains(&SyntaxKind::Not));
}

#[test]
fn type_test_is_not_carries_the_not_token() {
    let out = parse_expr_str("a is not String");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let expr = first_expr_child(&out);
    assert_eq!(expr.kind, SyntaxKind::TypeTestExpr);
    assert!(token_kinds(expr).contains(&SyntaxKind::Not));
    assert!(token_kinds(expr).contains(&SyntaxKind::Is));
}

#[test]
fn prefix_not_parses_as_unary_expr() {
    let out = parse_expr_str("not x");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let expr = first_expr_child(&out);
    assert_eq!(expr.kind, SyntaxKind::UnaryExpr);
    assert!(token_kinds(expr).contains(&SyntaxKind::Not));
}

#[test]
fn type_algebra_works_inside_parens() {
    let out = parse_expr_str("(a and b)");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let paren = first_expr_child(&out);
    assert_eq!(paren.kind, SyntaxKind::ParenExpr);
    assert!(find_first(paren, SyntaxKind::BinaryExpr).is_some());
}

#[test]
fn is_binds_tighter_than_and() {
    // `x is Int and y is Dog` => BinaryExpr(And) over two TypeTestExprs.
    let out = parse_expr_str("x is Int and y is Dog");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let expr = first_expr_child(&out);
    assert_eq!(expr.kind, SyntaxKind::BinaryExpr);
    assert!(token_kinds(expr).contains(&SyntaxKind::And));
    let tests: usize = expr
        .children
        .iter()
        .filter(
            |c| matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::TypeTestExpr),
        )
        .count();
    assert_eq!(tests, 2, "both operands are type tests");
}

#[test]
fn and_binds_tighter_than_or() {
    // `a and b or c` => BinaryExpr(Or) whose left is BinaryExpr(And).
    let out = parse_expr_str("a and b or c");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let outer = first_expr_child(&out);
    assert_eq!(outer.kind, SyntaxKind::BinaryExpr);
    assert!(token_kinds(outer).contains(&SyntaxKind::Or));
    let inner = direct_child(outer, SyntaxKind::BinaryExpr).expect("inner BinaryExpr");
    assert!(token_kinds(inner).contains(&SyntaxKind::And));
}

#[test]
fn not_binds_tighter_than_and() {
    // `not a and b` => BinaryExpr(And) whose left is UnaryExpr(not a).
    let out = parse_expr_str("not a and b");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let outer = first_expr_child(&out);
    assert_eq!(outer.kind, SyntaxKind::BinaryExpr);
    assert!(token_kinds(outer).contains(&SyntaxKind::And));
    assert!(direct_child(outer, SyntaxKind::UnaryExpr).is_some());
}

#[test]
fn not_binds_looser_than_is() {
    // `not x is Int` => UnaryExpr(not (x is Int)): the TypeTestExpr is
    // nested under the prefix `not`, not a sibling.
    let out = parse_expr_str("not x is Int");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let outer = first_expr_child(&out);
    assert_eq!(outer.kind, SyntaxKind::UnaryExpr);
    assert!(direct_child(outer, SyntaxKind::TypeTestExpr).is_some());
}

#[test]
fn type_test_left_operand_absorbs_with() {
    // `q with p is Admin` => TypeTestExpr whose left operand is a WithExpr
    // (the test tier is looser than `with`).
    let out = parse_expr_str("q with p is Admin");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let expr = first_expr_child(&out);
    assert_eq!(expr.kind, SyntaxKind::TypeTestExpr);
    assert!(direct_child(expr, SyntaxKind::WithExpr).is_some());
}

#[test]
fn or_after_is_joins_two_tests_not_a_union() {
    // `x is Cat or x is Dog` => BinaryExpr(Or) over two TypeTestExprs —
    // the `or` is the value-level connective, not a `Cat or Dog` union on
    // the right of one `is`.
    let out = parse_expr_str("x is Cat or x is Dog");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let expr = first_expr_child(&out);
    assert_eq!(expr.kind, SyntaxKind::BinaryExpr);
    assert!(token_kinds(expr).contains(&SyntaxKind::Or));
    let tests: usize = expr
        .children
        .iter()
        .filter(
            |c| matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::TypeTestExpr),
        )
        .count();
    assert_eq!(tests, 2);
    // No UnionType anywhere — the type RHS of each `is` is a single type.
    assert!(find_first(expr, SyntaxKind::UnionType).is_none());
}

// -- Error productions ------------------------------------------------

#[test]
fn empty_input_emits_no_e0048() {
    // Empty expression input means: no primary attempted, no E0048.
    // (The synthetic SourceFile is closed; recovery would only fire
    // if parse_expr is called on a non-EOF cursor that lacks a primary.)
    let out = parse_expr_str("");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
}

#[test]
fn unexpected_token_emits_e0048() {
    // `+` alone is not a valid primary; parse_primary emits E0048 and
    // an empty Error. The lone `+` then sits unconsumed in the trailing
    // Error wrapper.
    let out = parse_expr_str("+");
    assert!(codes(&out).contains(&"E0048"), "codes={:?}", codes(&out));
}

#[test]
fn unterminated_paren_emits_e0049() {
    let out = parse_expr_str("(1 + 2");
    assert!(codes(&out).contains(&"E0049"), "codes={:?}", codes(&out));
}

#[test]
fn unterminated_arg_list_emits_e0050() {
    let out = parse_expr_str("f(1, 2");
    assert!(codes(&out).contains(&"E0050"), "codes={:?}", codes(&out));
}

#[test]
fn member_with_no_ident_emits_e0051() {
    let out = parse_expr_str("foo.");
    assert!(codes(&out).contains(&"E0051"), "codes={:?}", codes(&out));
}

#[test]
fn path_with_no_ident_after_colon2_emits_e0052() {
    let out = parse_expr_str("Foo::");
    assert!(codes(&out).contains(&"E0052"), "codes={:?}", codes(&out));
}

#[test]
fn empty_parens_emits_e0048_inside() {
    // `()` is not a unit literal in slice 10 — it's a paren-wrapped
    // empty expression. parse_primary inside the parens has no token
    // to consume, emits E0048, and the closing `)` still matches.
    let out = parse_expr_str("()");
    assert!(codes(&out).contains(&"E0048"));
}

// -- Turbofish boundary ----------------------------------------------

// Slice 24 lifted the slice-10 turbofish guard on `parse_path_expr`,
// so `Foo::<T>(x)` now parses as a CallExpr whose callee is a PathExpr
// with a `Turbofish` tail. The slice-10 "stops at preceding ident"
// regression test is gone; comprehensive turbofish coverage lives in
// `tests/turbofish.rs`.

// -- Byte-completeness -----------------------------------------------

#[test]
fn expr_tree_is_byte_complete() {
    for src in [
        "42",
        "foo",
        "Foo::Bar::baz",
        "(1 + 2)",
        "-5",
        "f()",
        "f(1, 2, 3)",
        "foo.bar.baz()",
        "Foo::Bar(x).field",
        "1 + 2 * 3 - 4 / 5 % 6",
        "a + b < c + d",
        "1 + 2 == 3 + 4",
    ] {
        let out = parse_expr_str(src);
        assert_eq!(
            ck_syntax::cst_to_source(&out.tree, src),
            src,
            "round-trip failed for {src:?}"
        );
    }
}

// -- Helpers ----------------------------------------------------------

fn token_kinds(node: &SyntaxNode) -> Vec<SyntaxKind> {
    node.children
        .iter()
        .filter_map(|c| match c {
            ck_syntax::SyntaxChild::Token(t) => Some(t.kind),
            ck_syntax::SyntaxChild::Node(_) => None,
        })
        .collect()
}

/// First direct child of `node` whose kind matches `kind`. Non-recursive
/// (use `find_first` from `tests/mod.rs` for the recursive variant).
fn direct_child(node: &SyntaxNode, kind: SyntaxKind) -> Option<&SyntaxNode> {
    node.children.iter().find_map(|c| match c {
        ck_syntax::SyntaxChild::Node(n) => (n.kind == kind).then_some(n.as_ref()),
        ck_syntax::SyntaxChild::Token(_) => None,
    })
}
