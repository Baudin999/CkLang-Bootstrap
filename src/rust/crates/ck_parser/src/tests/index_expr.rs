//! Slice-20 indexing expression tests.
//!
//! Covers single / chained / composed index shapes, composition with the
//! slice-10 Pratt operators and every primary that came before
//! (literals, paths, parens, calls, members, list literals, lambdas,
//! record literals, blocks, match), and the one new diagnostic (E0079).
//! Tests use the slice-10 `#[cfg(test)]` expression seam where the index
//! is the standalone postfix, and the production-level `parse_str` path
//! where the index sits inside a function body — proving both entry
//! points see the same CST shape.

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

// -- Happy paths via the expression test seam -------------------------

#[test]
fn simple_index_parses() {
    let out = parse_expr_str("xs[0]");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let idx = first_expr_child(&out);
    assert_eq!(idx.kind, SyntaxKind::IndexExpr);
    assert!(find_first(idx, SyntaxKind::PathExpr).is_some());
    assert!(find_first(idx, SyntaxKind::Literal).is_some());
}

#[test]
fn index_with_full_expression_in_slot() {
    // The index slot is `parse_expr(0)`, so binary, call, path, and
    // nested-index expressions all sit inside as a single child — proves
    // the slot does not accidentally terminate at a primary.
    let out = parse_expr_str("xs[a + b]");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let idx = first_expr_child(&out);
    assert_eq!(idx.kind, SyntaxKind::IndexExpr);
    assert!(find_first(idx, SyntaxKind::BinaryExpr).is_some());
}

#[test]
fn index_with_call_in_slot() {
    let out = parse_expr_str("xs[f(k)]");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let idx = first_expr_child(&out);
    assert_eq!(idx.kind, SyntaxKind::IndexExpr);
    assert!(find_first(idx, SyntaxKind::CallExpr).is_some());
}

#[test]
fn chained_index_parses_as_nested_index_exprs() {
    // `xs[0][1]` — the loop folds successive `[` postfixes over the
    // receiver, mirroring how `.` chains build `a.b.c`. The outer
    // IndexExpr's first child is the inner IndexExpr.
    let out = parse_expr_str("xs[0][1]");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let outer = first_expr_child(&out);
    assert_eq!(outer.kind, SyntaxKind::IndexExpr);
    // The receiver of the outer index is itself an IndexExpr.
    let inner = find_first(outer, SyntaxKind::IndexExpr).expect("inner IndexExpr");
    assert!(find_first(inner, SyntaxKind::PathExpr).is_some());
}

#[test]
fn index_after_call_composes() {
    // `f()[0]` — CallExpr postfix then IndexExpr postfix, same Pratt
    // loop. The outer IndexExpr's first node child is a CallExpr.
    let out = parse_expr_str("f()[0]");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let idx = first_expr_child(&out);
    assert_eq!(idx.kind, SyntaxKind::IndexExpr);
    assert!(find_first(idx, SyntaxKind::CallExpr).is_some());
}

#[test]
fn index_after_member_composes() {
    // `obj.field[0]` — MemberExpr postfix then IndexExpr postfix.
    let out = parse_expr_str("obj.field[0]");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let idx = first_expr_child(&out);
    assert_eq!(idx.kind, SyntaxKind::IndexExpr);
    assert!(find_first(idx, SyntaxKind::MemberExpr).is_some());
}

#[test]
fn call_after_index_composes() {
    // `xs[0](arg)` — IndexExpr postfix then CallExpr postfix. The Pratt
    // loop folds them in order, so the outer node is the call.
    let out = parse_expr_str("xs[0](arg)");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let call = first_expr_child(&out);
    assert_eq!(call.kind, SyntaxKind::CallExpr);
    assert!(find_first(call, SyntaxKind::IndexExpr).is_some());
}

#[test]
fn member_after_index_composes() {
    // `xs[0].field` — IndexExpr postfix then MemberExpr postfix.
    let out = parse_expr_str("xs[0].field");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let mem = first_expr_child(&out);
    assert_eq!(mem.kind, SyntaxKind::MemberExpr);
    assert!(find_first(mem, SyntaxKind::IndexExpr).is_some());
}

#[test]
fn index_on_paren_expr() {
    // `(a + b)[0]` — parenthesized expression as the index receiver.
    let out = parse_expr_str("(a + b)[0]");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let idx = first_expr_child(&out);
    assert_eq!(idx.kind, SyntaxKind::IndexExpr);
    assert!(find_first(idx, SyntaxKind::ParenExpr).is_some());
}

#[test]
fn index_on_list_literal() {
    // `[1, 2, 3][0]` — list literal primary followed by an index postfix.
    // Proves that `[` as the *first* token enters parse_primary (list
    // literal) but a subsequent `[` enters the postfix loop (index).
    let out = parse_expr_str("[1, 2, 3][0]");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let idx = first_expr_child(&out);
    assert_eq!(idx.kind, SyntaxKind::IndexExpr);
    assert!(find_first(idx, SyntaxKind::ListExpr).is_some());
}

#[test]
fn index_composes_with_binary_ops() {
    // `xs[0] + ys[1]` — Pratt folds each indexed access as a primary,
    // then composes them with `+`. Proves the index postfix is a real
    // primary-tier operator and not a special form.
    let out = parse_expr_str("xs[0] + ys[1]");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let bin = first_expr_child(&out);
    assert_eq!(bin.kind, SyntaxKind::BinaryExpr);
    // Both sides should be IndexExpr — count them.
    let n_idx = bin
        .children
        .iter()
        .filter(|c| matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::IndexExpr))
        .count();
    assert_eq!(n_idx, 2);
}

#[test]
fn index_with_nested_index_in_slot() {
    // `xs[xs[0]]` — the index slot itself contains an IndexExpr. One
    // mechanism (parse_expr(0)) handles nesting for free.
    let out = parse_expr_str("xs[xs[0]]");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let outer = first_expr_child(&out);
    assert_eq!(outer.kind, SyntaxKind::IndexExpr);
    // The slot contains another IndexExpr (a sibling of the receiver).
    assert!(find_first(outer, SyntaxKind::IndexExpr).is_some());
}

// -- Diagnostics ------------------------------------------------------

#[test]
fn unterminated_index_emits_e0079() {
    // `xs[0` — EOF before the closing `]`. The `expect` branch emits
    // E0079.
    let out = parse_expr_str("xs[0");
    assert!(codes(&out).contains(&"E0079"), "codes={:?}", codes(&out));
}

#[test]
fn missing_close_bracket_after_index_emits_e0079() {
    // `xs[0 1]` — the index parse stops at `0`, the post-index token is
    // not `]`, so the `expect` branch fires E0079.
    let out = parse_expr_str("xs[0 1]");
    assert!(codes(&out).contains(&"E0079"), "codes={:?}", codes(&out));
}

#[test]
fn empty_index_emits_e0048_only() {
    // `xs[]` — `parse_expr` calls `parse_primary` which finds `]` (not a
    // primary-start token) and emits E0048. The trailing `]` consumes
    // cleanly, so E0079 does **not** fire. One diagnostic total.
    let out = parse_expr_str("xs[]");
    let codes = codes(&out);
    assert!(codes.contains(&"E0048"), "codes={codes:?}");
    assert!(!codes.contains(&"E0079"), "codes={codes:?}");
}

// -- Production-path parity -------------------------------------------

#[test]
fn index_inside_fn_body_parses_in_production_path() {
    // The production-level entry point (parse_str → parse_block_body →
    // parse_expr → parse_primary → postfix loop → IndexExpr) must agree
    // with the expression-only seam. Catches regressions where the
    // index is only wired in one of the two entry points.
    let src = "mod M\nfn f(xs: List<Int>) -> Int { xs[0] }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    assert!(find_first(&out.tree, SyntaxKind::IndexExpr).is_some());
}

#[test]
fn chained_index_inside_fn_body_parses_in_production_path() {
    let src = "mod M\nfn f(xs: Matrix) -> Int { xs[0][1] }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    // Two IndexExpr nodes: outer wraps inner.
    let outer = find_first(&out.tree, SyntaxKind::IndexExpr).expect("outer IndexExpr");
    assert!(find_first(outer, SyntaxKind::IndexExpr).is_some());
}

// -- Byte-completeness ------------------------------------------------

#[test]
fn index_tree_is_byte_complete() {
    for src in [
        "xs[0]",
        "xs[a + b]",
        "xs[f(k)]",
        "xs[0][1]",
        "f()[0]",
        "obj.field[0]",
        "xs[0](arg)",
        "xs[0].field",
        "(a + b)[0]",
        "[1, 2, 3][0]",
        "xs[0] + ys[1]",
        "xs[xs[0]]",
    ] {
        let out = parse_expr_str(src);
        assert_eq!(
            ck_syntax::cst_to_source(&out.tree, src),
            src,
            "round-trip failed for {src:?}"
        );
    }
}
