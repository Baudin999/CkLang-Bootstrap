//! Slice-18 list-literal expression tests.
//!
//! Covers the empty form `[]`, single / multi / nested / trailing-comma
//! element shapes, composition with the slice-10 Pratt operators and
//! slice-17 lambdas, and the one new diagnostic (E0075). Tests use the
//! slice-10 `#[cfg(test)]` expression seam where the list literal is the
//! standalone primary, and the production-level `parse_str` path where
//! the list sits inside a function body — proving both entry points see
//! the same CST shape.

use super::*;
use crate::expr::parse_expression;
use ck_lex::SyntaxKind;

fn parse_expr_str(src: &str) -> ParseOutput {
    parse_expression(FileId(0), lex(FileId(0), src))
}

fn first_expr_child(out: &ParseOutput) -> &SyntaxNode {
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

fn element_count(list: &SyntaxNode, kind: SyntaxKind) -> usize {
    list.children
        .iter()
        .filter(|c| matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == kind))
        .count()
}

// -- Happy paths via the expression test seam -------------------------

#[test]
fn empty_list_parses() {
    let out = parse_expr_str("[]");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let l = first_expr_child(&out);
    assert_eq!(l.kind, SyntaxKind::ListExpr);
    assert_eq!(element_count(l, SyntaxKind::Literal), 0);
    assert_eq!(element_count(l, SyntaxKind::PathExpr), 0);
}

#[test]
fn single_element_list_parses() {
    let out = parse_expr_str("[42]");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let l = first_expr_child(&out);
    assert_eq!(l.kind, SyntaxKind::ListExpr);
    assert_eq!(element_count(l, SyntaxKind::Literal), 1);
}

#[test]
fn multi_element_list_parses() {
    let out = parse_expr_str("[1, 2, 3]");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let l = first_expr_child(&out);
    assert_eq!(l.kind, SyntaxKind::ListExpr);
    assert_eq!(element_count(l, SyntaxKind::Literal), 3);
}

#[test]
fn list_with_trailing_comma_parses() {
    // Same trailing-comma convention as record fields / params / arg
    // lists / list patterns — slice 18 reuses the eat-comma-then-peek
    // loop, so the trailing form is a one-line addition for free.
    let out = parse_expr_str("[1, 2, 3,]");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let l = first_expr_child(&out);
    assert_eq!(l.kind, SyntaxKind::ListExpr);
    assert_eq!(element_count(l, SyntaxKind::Literal), 3);
}

#[test]
fn list_elements_are_full_expressions() {
    // Each element is parsed via `parse_expr(0)`, so binary, member,
    // call, and path expressions all sit inside the list as a single
    // child node — proving the element slot does not accidentally
    // terminate at a primary.
    let out = parse_expr_str("[a + b, xs.head(), Foo::Bar]");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let l = first_expr_child(&out);
    assert_eq!(l.kind, SyntaxKind::ListExpr);
    assert!(find_first(l, SyntaxKind::BinaryExpr).is_some());
    assert!(find_first(l, SyntaxKind::CallExpr).is_some());
    assert!(find_first(l, SyntaxKind::PathExpr).is_some());
}

#[test]
fn nested_list_parses() {
    // `[[1, 2], [3, 4]]` — the outer list's element slot is itself a
    // ListExpr. One mechanism (lists-are-primary) covers nesting for
    // free, mirroring how slice 11's block-as-primary handles
    // `{ { 1 } }`.
    let out = parse_expr_str("[[1, 2], [3, 4]]");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let outer = first_expr_child(&out);
    assert_eq!(outer.kind, SyntaxKind::ListExpr);
    assert_eq!(element_count(outer, SyntaxKind::ListExpr), 2);
}

#[test]
fn list_in_call_argument_composes() {
    // `xs.append([3])` — the slice-10 postfix call wraps the list
    // literal as an argument. One CST: the outer `.append()` is a
    // CallExpr over a MemberExpr; the call's ArgList holds the inner
    // ListExpr.
    let out = parse_expr_str("xs.append([3])");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let call = first_expr_child(&out);
    assert_eq!(call.kind, SyntaxKind::CallExpr);
    assert!(find_first(call, SyntaxKind::ListExpr).is_some());
}

#[test]
fn list_composes_with_binary_ops() {
    // `[1, 2] + xs` — Pratt folds the list literal as the LHS of `+`.
    // Proves the list literal is a real primary and not a special
    // form.
    let out = parse_expr_str("[1, 2] + xs");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let bin = first_expr_child(&out);
    assert_eq!(bin.kind, SyntaxKind::BinaryExpr);
    assert!(find_first(bin, SyntaxKind::ListExpr).is_some());
}

#[test]
fn list_with_lambda_element_parses() {
    // A lambda is a primary; nothing about the element slot blocks it.
    // The motivating shape would be `fns.map((x: Int) => x + 1)` but the
    // raw `[(x: Int) => x * 2]` form is sufficient to prove composition.
    let out = parse_expr_str("[(x: Int) => x * 2]");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let l = first_expr_child(&out);
    assert_eq!(l.kind, SyntaxKind::ListExpr);
    assert!(find_first(l, SyntaxKind::LambdaExpr).is_some());
}

// -- Diagnostics ------------------------------------------------------

#[test]
fn unterminated_list_emits_e0075() {
    // `[1, 2` — EOF before the closing `]`. The loop's "at_eof" branch
    // emits E0075 and breaks.
    let out = parse_expr_str("[1, 2");
    assert!(codes(&out).contains(&"E0075"), "codes={:?}", codes(&out));
}

#[test]
fn missing_close_bracket_after_element_emits_e0075() {
    // `[1 2]` — the element parse stops at `2`, the post-element
    // disambiguator sees neither `,` nor `]`, so the loop's
    // "expected `]`" branch fires E0075 and breaks.
    let out = parse_expr_str("[1 2]");
    assert!(codes(&out).contains(&"E0075"), "codes={:?}", codes(&out));
}

#[test]
fn list_inside_fn_body_parses_in_production_path() {
    // The production-level entry point (parse_str → parse_block_body
    // → parse_expr → parse_primary → list) must agree with the
    // expression-only seam. This catches regressions where the list
    // is only wired in one of the two entry points.
    let src = "mod M\nfn f() { let xs = [1, 2, 3]; xs }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    assert!(find_first(&out.tree, SyntaxKind::ListExpr).is_some());
}

#[test]
fn empty_list_inside_fn_body_parses_in_production_path() {
    // `[]` is the empty-list literal per docs/syntax.md#list-patterns;
    // the production-level path must accept it as a trailing
    // expression in a block.
    let src = "mod M\nfn empty() -> List<Int> { [] }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    assert!(find_first(&out.tree, SyntaxKind::ListExpr).is_some());
}

// -- Byte-completeness ------------------------------------------------

#[test]
fn list_tree_is_byte_complete() {
    for src in [
        "[]",
        "[42]",
        "[1, 2, 3]",
        "[1, 2, 3,]",
        "[a + b, xs.head(), Foo::Bar]",
        "[[1, 2], [3, 4]]",
        "xs.append([3])",
        "[1, 2] + xs",
        "[(x: Int) => x * 2]",
    ] {
        let out = parse_expr_str(src);
        assert_eq!(
            ck_syntax::cst_to_source(&out.tree, src),
            src,
            "round-trip failed for {src:?}"
        );
    }
}
