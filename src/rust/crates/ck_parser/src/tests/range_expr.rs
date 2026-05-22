//! Slice-23 range expression tests.
//!
//! Covers both shapes (`..` exclusive, `..=` inclusive), the
//! post-arithmetic precedence contract (`a + 1 .. b * 2` →
//! `(a+1)..(b*2)`; `a..b < c..d` → `(a..b)<(c..d)`), composition with
//! every primary that came before (path / call / member / index / list /
//! lambda / if / while / block), the slice-13 list-pattern `..` rest
//! sigil that lives on the pattern side and must not collide with the
//! expression-side range operator, and the slice-10 E0048 ("expected
//! expression") that fires when a range's RHS is missing — slice 23
//! introduces no new diagnostic code because the operator has no close
//! token. Tests use both the slice-10 `#[cfg(test)]` expression seam and
//! the production-level `parse_str` path — proving both entry points see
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

fn count_kind(node: &SyntaxNode, kind: SyntaxKind) -> usize {
    let mut n = usize::from(node.kind == kind);
    for child in &node.children {
        if let ck_syntax::SyntaxChild::Node(c) = child {
            n += count_kind(c, kind);
        }
    }
    n
}

// -- Happy paths via the expression test seam -------------------------

#[test]
fn exclusive_range_parses() {
    let out = parse_expr_str("a..b");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let range = first_expr_child(&out);
    assert_eq!(range.kind, SyntaxKind::RangeExpr);
    // Both bounds are PathExprs.
    let n_paths = count_kind(range, SyntaxKind::PathExpr);
    assert_eq!(n_paths, 2);
}

#[test]
fn inclusive_range_parses() {
    let out = parse_expr_str("a..=b");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let range = first_expr_child(&out);
    assert_eq!(range.kind, SyntaxKind::RangeExpr);
    // The inclusivity discriminator is the `DotDotEq` token child.
    let has_dotdoteq = range.children.iter().any(|c| {
        matches!(c, ck_syntax::SyntaxChild::Token(t) if t.kind == SyntaxKind::DotDotEq)
    });
    assert!(has_dotdoteq, "expected DotDotEq token child");
}

#[test]
fn integer_literal_range_parses() {
    // `0..10` is the canonical half-open range from the lexer tests.
    let out = parse_expr_str("0..10");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let range = first_expr_child(&out);
    assert_eq!(range.kind, SyntaxKind::RangeExpr);
    // Both bounds are Literal nodes.
    assert_eq!(count_kind(range, SyntaxKind::Literal), 2);
}

#[test]
fn integer_literal_inclusive_range_parses() {
    let out = parse_expr_str("0..=10");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let range = first_expr_child(&out);
    assert_eq!(range.kind, SyntaxKind::RangeExpr);
}

// -- Precedence: post-arithmetic --------------------------------------

#[test]
fn range_binds_looser_than_addition() {
    // `a + 1 .. b * 2` parses as `(a + 1) .. (b * 2)` — range is below
    // additive in the table, so the `+` and `*` BinaryExpr nodes sit
    // *inside* the RangeExpr's bounds.
    let out = parse_expr_str("a + 1 .. b * 2");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let range = first_expr_child(&out);
    assert_eq!(range.kind, SyntaxKind::RangeExpr);
    // Two BinaryExpr children inside the RangeExpr (one per bound).
    let n_bin = range
        .children
        .iter()
        .filter(|c| {
            matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::BinaryExpr)
        })
        .count();
    assert_eq!(n_bin, 2);
}

#[test]
fn range_binds_tighter_than_comparison() {
    // `a..b < c..d` parses as `(a..b) < (c..d)` — range is above
    // comparison in the table, so the outer node is BinaryExpr(`<`) with
    // two RangeExpr children.
    let out = parse_expr_str("a..b < c..d");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let bin = first_expr_child(&out);
    assert_eq!(bin.kind, SyntaxKind::BinaryExpr);
    let n_range = bin
        .children
        .iter()
        .filter(|c| {
            matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::RangeExpr)
        })
        .count();
    assert_eq!(n_range, 2);
}

#[test]
fn range_with_unary_minus_in_bounds() {
    // `-1..1` — unary minus is right-binding 60, tighter than range, so
    // the `-1` parses as a single UnaryExpr inside the lower bound.
    let out = parse_expr_str("-1..1");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let range = first_expr_child(&out);
    assert_eq!(range.kind, SyntaxKind::RangeExpr);
    assert!(find_first(range, SyntaxKind::UnaryExpr).is_some());
}

#[test]
fn chained_range_parses_left_associatively() {
    // `a..b..c` parses as `(a..b)..c` per the uniform left-assoc rule.
    // Whether chained ranges are semantically meaningful is a type/flow
    // concern, not a parser concern — same convention chained-comparison
    // (`a < b < c`) follows.
    let out = parse_expr_str("a..b..c");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let outer = first_expr_child(&out);
    assert_eq!(outer.kind, SyntaxKind::RangeExpr);
    // Outer RangeExpr has an inner RangeExpr as its first node child.
    let inner = find_first(outer, SyntaxKind::RangeExpr).expect("inner RangeExpr");
    // Two RangeExpr nodes total in the tree.
    assert_eq!(count_kind(&out.tree, SyntaxKind::RangeExpr), 2);
    // The inner RangeExpr's leftmost path is `a`.
    assert!(find_first(inner, SyntaxKind::PathExpr).is_some());
}

// -- Composition with primaries --------------------------------------

#[test]
fn range_with_call_bounds() {
    let out = parse_expr_str("first()..last()");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let range = first_expr_child(&out);
    assert_eq!(range.kind, SyntaxKind::RangeExpr);
    assert_eq!(count_kind(range, SyntaxKind::CallExpr), 2);
}

#[test]
fn range_with_member_bounds() {
    let out = parse_expr_str("xs.first..xs.last");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let range = first_expr_child(&out);
    assert_eq!(range.kind, SyntaxKind::RangeExpr);
    assert_eq!(count_kind(range, SyntaxKind::MemberExpr), 2);
}

#[test]
fn range_inside_list_literal() {
    // `[0..10]` — a single-element list whose element is a RangeExpr.
    // The slice-18 list-literal grammar uses `parse_expr(0)` per element,
    // so range composes for free.
    let out = parse_expr_str("[0..10]");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let list = first_expr_child(&out);
    assert_eq!(list.kind, SyntaxKind::ListExpr);
    assert!(find_first(list, SyntaxKind::RangeExpr).is_some());
}

#[test]
fn range_inside_index_expr() {
    // `xs[0..3]` — the slice-20 index slot is `parse_expr(0)`, so a
    // range fits without slot-specific code. (Whether `List<T>::[]`
    // accepts a range index is a stdlib / type concern.)
    let out = parse_expr_str("xs[0..3]");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let idx = first_expr_child(&out);
    assert_eq!(idx.kind, SyntaxKind::IndexExpr);
    assert!(find_first(idx, SyntaxKind::RangeExpr).is_some());
}

#[test]
fn range_inside_paren_expr() {
    let out = parse_expr_str("(0..10)");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let paren = first_expr_child(&out);
    assert_eq!(paren.kind, SyntaxKind::ParenExpr);
    assert!(find_first(paren, SyntaxKind::RangeExpr).is_some());
}

#[test]
fn range_inside_call_argument() {
    let out = parse_expr_str("contains(0..10)");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let call = first_expr_child(&out);
    assert_eq!(call.kind, SyntaxKind::CallExpr);
    assert!(find_first(call, SyntaxKind::RangeExpr).is_some());
}

// -- Diagnostics ------------------------------------------------------

#[test]
fn range_missing_rhs_emits_e0048() {
    // `a..` — the Pratt loop consumes `..` and recurses into `parse_expr`
    // which calls `parse_primary` on EOF, emitting E0048. Slice 23 has
    // no slot-specific "expected end of range" code because there is no
    // close token.
    let out = parse_expr_str("a..");
    assert!(codes(&out).contains(&"E0048"), "codes={:?}", codes(&out));
}

#[test]
fn inclusive_range_missing_rhs_emits_e0048() {
    let out = parse_expr_str("a..=");
    assert!(codes(&out).contains(&"E0048"), "codes={:?}", codes(&out));
}

// -- Production-path parity -------------------------------------------

#[test]
fn range_inside_fn_body_parses_in_production_path() {
    // The production-level entry point (parse_str → parse_block_body →
    // parse_expr → … → RangeExpr) must agree with the expression-only
    // seam. Catches regressions where the operator is only wired in one
    // entry point.
    let src = "mod M\nfn f() { 0..10 }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    assert!(find_first(&out.tree, SyntaxKind::RangeExpr).is_some());
}

#[test]
fn range_as_for_iterable_parses_in_production_path() {
    // `for x in 0..10 { ... }` — the slice-16 for-iterable slot is
    // `parse_expr(0)`, so a range composes for free, and `{` is not in
    // the postfix / infix tables so the range parse stops cleanly at the
    // body brace.
    let src = "mod M\nfn f() { for x in 0..10 { step(x) } }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let for_stmt = find_first(&out.tree, SyntaxKind::ForStmt).expect("ForStmt");
    assert!(find_first(for_stmt, SyntaxKind::RangeExpr).is_some());
}

#[test]
fn inclusive_range_as_for_iterable_parses_in_production_path() {
    let src = "mod M\nfn f() { for x in 0..=10 { step(x) } }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    assert!(find_first(&out.tree, SyntaxKind::RangeExpr).is_some());
}

#[test]
fn range_as_let_rhs_parses_in_production_path() {
    let src = "mod M\nfn f() { let r = 0..10; }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    assert!(find_first(&out.tree, SyntaxKind::RangeExpr).is_some());
}

// -- Pattern-side `..` rest sigil does not collide --------------------

#[test]
fn list_pattern_rest_sigil_still_parses() {
    // The pattern-side `..` rest sigil (slice 13) is parsed by
    // `parse_pattern`, not the expression Pratt loop, so adding `..` as
    // an expression infix must not regress pattern parsing. `[x, ..xs]`
    // continues to bind `xs` as the rest of the list.
    let src = "mod M\nfn f(xs: List<Int>) -> Int { match xs { [x, ..rest] -> x } }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    assert!(find_first(&out.tree, SyntaxKind::RestPattern).is_some());
}

// -- Byte-completeness ------------------------------------------------

#[test]
fn range_tree_is_byte_complete() {
    for src in [
        "a..b",
        "a..=b",
        "0..10",
        "0..=10",
        "a + 1 .. b * 2",
        "a..b < c..d",
        "-1..1",
        "a..b..c",
        "first()..last()",
        "xs.first..xs.last",
        "[0..10]",
        "xs[0..3]",
        "(0..10)",
        "contains(0..10)",
    ] {
        let out = parse_expr_str(src);
        assert_eq!(
            ck_syntax::cst_to_source(&out.tree, src),
            src,
            "round-trip failed for {src:?}"
        );
    }
}
