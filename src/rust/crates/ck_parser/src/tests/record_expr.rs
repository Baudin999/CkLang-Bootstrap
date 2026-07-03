//! Slice-19 record-literal expression tests.
//!
//! Covers single / multi / nested / trailing-comma field shapes,
//! composition with the slice-10 Pratt operators / call / member /
//! list / lambda primaries, the three new diagnostics
//! (E0076..E0078), the pun-shorthand-disabled rule, and the
//! non-regression cases for the body braces of slice-14 `match` and
//! slice-16 `for`. Tests use the slice-10 `#[cfg(test)]` expression
//! seam for unit-level shape checks and the production-level
//! `parse_str` path for the disambiguator's interaction with the
//! surrounding block-bodied control flow.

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

fn child_count(node: &SyntaxNode, kind: SyntaxKind) -> usize {
    node.children
        .iter()
        .filter(|c| matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == kind))
        .count()
}

// -- Happy paths via the expression test seam -------------------------

#[test]
fn single_field_record_parses() {
    let out = parse_expr_str("Point { x: 1 }");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let r = first_expr_child(&out);
    assert_eq!(r.kind, SyntaxKind::RecordExpr);
    let list = find_first(r, SyntaxKind::RecordExprFieldList).expect("RecordExprFieldList");
    assert_eq!(child_count(list, SyntaxKind::RecordExprField), 1);
}

#[test]
fn multi_field_record_parses() {
    let out = parse_expr_str("Point { x: 1, y: 2 }");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let r = first_expr_child(&out);
    assert_eq!(r.kind, SyntaxKind::RecordExpr);
    let list = find_first(r, SyntaxKind::RecordExprFieldList).expect("RecordExprFieldList");
    assert_eq!(child_count(list, SyntaxKind::RecordExprField), 2);
}

#[test]
fn trailing_comma_record_parses() {
    // Same trailing-comma convention as record fields / params / arg
    // lists / list literals / list patterns — slice 19 reuses the
    // eat-comma-then-peek loop, so the trailing form is a one-line
    // addition for free.
    let out = parse_expr_str("Point { x: 1, y: 2, }");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let r = first_expr_child(&out);
    assert_eq!(r.kind, SyntaxKind::RecordExpr);
}

#[test]
fn record_field_value_is_a_full_expression() {
    // Each field value is parsed via `parse_expr(0)`, so binary, call,
    // member, list, lambda, match all sit inside the field as a single
    // child node — proving the value slot does not accidentally
    // terminate at a primary.
    let out = parse_expr_str("R { x: a + b, y: xs.head(), z: [1, 2], f: (n: Int) => n + 1 }");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let r = first_expr_child(&out);
    assert_eq!(r.kind, SyntaxKind::RecordExpr);
    assert!(find_first(r, SyntaxKind::BinaryExpr).is_some());
    assert!(find_first(r, SyntaxKind::CallExpr).is_some());
    assert!(find_first(r, SyntaxKind::ListExpr).is_some());
    assert!(find_first(r, SyntaxKind::LambdaExpr).is_some());
}

/// Recursive count of `RecordExpr` nodes anywhere under `node`. Lives
/// at module scope (not inside the test) to satisfy
/// `clippy::items_after_statements` under the pedantic gate.
fn count_record_descendants(node: &SyntaxNode) -> usize {
    let mut n = 0;
    for child in &node.children {
        if let ck_syntax::SyntaxChild::Node(c) = child {
            if c.kind == SyntaxKind::RecordExpr {
                n += 1;
            }
            n += count_record_descendants(c);
        }
    }
    n
}

#[test]
fn nested_record_parses() {
    // `Outer { inner: Inner { x: 1 } }` — the outer field's value is
    // itself a `RecordExpr`. The disambiguator's balanced-brace scan
    // tracks brace depth, so the inner `}` does not prematurely close
    // the outer field-list-value scan.
    let out = parse_expr_str("Outer { inner: Inner { x: 1 } }");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let outer = first_expr_child(&out);
    assert_eq!(outer.kind, SyntaxKind::RecordExpr);
    // Outer is one RecordExpr; the nested Inner contributes one more
    // RecordExpr under outer's subtree. Recursive count proves the
    // brace-balance in `scan_field_value_disposition` does the right
    // thing.
    assert_eq!(count_record_descendants(outer), 1);
}

#[test]
fn path_head_record_literal_parses() {
    // `Foo::Bar { x: 1 }` — multi-segment path head. The path is
    // wrapped under the RecordExpr alongside the field list.
    let out = parse_expr_str("Foo::Bar { x: 1 }");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let r = first_expr_child(&out);
    assert_eq!(r.kind, SyntaxKind::RecordExpr);
    assert!(find_first(r, SyntaxKind::PathExpr).is_some());
}

#[test]
fn record_composes_with_binary_op() {
    // `Point { x: 1 } == p` — Pratt folds the record literal as the
    // LHS of `==`. Proves the record literal is a real postfix
    // expression and not a statement-only form.
    let out = parse_expr_str("Point { x: 1 } == p");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let bin = first_expr_child(&out);
    assert_eq!(bin.kind, SyntaxKind::BinaryExpr);
    assert!(find_first(bin, SyntaxKind::RecordExpr).is_some());
}

#[test]
fn record_composes_in_call_argument() {
    // `update(Point { x: 1, y: 2 })` — the record literal sits inside
    // an ArgList. One CST: the call's ArgList holds the RecordExpr.
    let out = parse_expr_str("update(Point { x: 1, y: 2 })");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let call = first_expr_child(&out);
    assert_eq!(call.kind, SyntaxKind::CallExpr);
    assert!(find_first(call, SyntaxKind::RecordExpr).is_some());
}

#[test]
fn record_inside_list_literal_parses() {
    // `[Point { x: 1 }, Point { x: 2 }]` — list elements are full
    // expressions, so each element can be a record literal.
    let out = parse_expr_str("[Point { x: 1 }, Point { x: 2 }]");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let l = first_expr_child(&out);
    assert_eq!(l.kind, SyntaxKind::ListExpr);
    assert_eq!(child_count(l, SyntaxKind::RecordExpr), 2);
}

#[test]
fn record_member_access_chains() {
    // `Point { x: 1 }.x` — the postfix loop folds the record literal
    // first (LBrace branch) and then the member access (Dot branch).
    let out = parse_expr_str("Point { x: 1 }.x");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let m = first_expr_child(&out);
    assert_eq!(m.kind, SyntaxKind::MemberExpr);
    assert!(find_first(m, SyntaxKind::RecordExpr).is_some());
}

// -- Disambiguator: block-bodied control flow stays intact ------------

#[test]
fn match_body_brace_does_not_become_record() {
    // `match xs { ... }` — the disambiguator's lookahead must see that
    // the brace body contains match arms (no top-level `Ident :`) and
    // leave the brace for the match-body slot. If the disambiguator
    // misclassified, the match production would emit E0061 instead.
    let src = "mod M\nfn f() { match xs { _ -> 1 } }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    assert!(find_first(&out.tree, SyntaxKind::MatchExpr).is_some());
    assert!(
        find_first(&out.tree, SyntaxKind::RecordExpr).is_none(),
        "match body wrongly wrapped in RecordExpr"
    );
}

#[test]
fn match_arm_with_typed_pattern_does_not_become_record() {
    // The motivating carve-out: `match e { x: T -> y }` — the first
    // arm's pattern is a TypeAssertPattern `x: T`, which means the
    // brace body starts with `Ident : Ident`. Without the `->`
    // carve-out in `scan_field_value_disposition`, the disambiguator
    // would slurp the body as a record literal. This test pins the
    // carve-out.
    let src = "mod M\nfn f() { match e { x: T -> y } }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    assert!(find_first(&out.tree, SyntaxKind::MatchExpr).is_some());
    assert!(
        find_first(&out.tree, SyntaxKind::RecordExpr).is_none(),
        "match body wrongly wrapped in RecordExpr"
    );
}

#[test]
fn for_body_brace_does_not_become_record() {
    // `for x in items { x }` — body contains no top-level `Ident :`,
    // so the disambiguator stays away and the for-statement claims
    // the brace.
    let src = "mod M\nfn f() { for x in items { x } }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    assert!(find_first(&out.tree, SyntaxKind::ForStmt).is_some());
    assert!(
        find_first(&out.tree, SyntaxKind::RecordExpr).is_none(),
        "for body wrongly wrapped in RecordExpr"
    );
}

#[test]
fn for_body_with_let_typed_does_not_become_record() {
    // `for x in items { let y: T = 5; y }` — body has `let y: T` which
    // looks like `Ident : Ident` at first glance. But `let` is the
    // first non-trivia, not `y`, so the disambiguator's first-Ident
    // check fails and the brace stays with the for-statement.
    let src = "mod M\nfn f() { for x in items { let y: T = 5; y } }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    assert!(find_first(&out.tree, SyntaxKind::ForStmt).is_some());
    assert!(find_first(&out.tree, SyntaxKind::RecordExpr).is_none());
}

#[test]
fn record_literal_inside_for_body_still_parses() {
    // The disambiguator does not break record literals nested inside
    // a for-body — only top-level brace decisions are affected. Here
    // `Point { x: i, y: i }` is a real record literal in expression
    // position inside the for-body.
    let src = "mod M\nfn f() { for i in xs { Point { x: i, y: i } } }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    assert!(find_first(&out.tree, SyntaxKind::ForStmt).is_some());
    assert!(find_first(&out.tree, SyntaxKind::RecordExpr).is_some());
}

// -- Empty record literals --------------------------------------------

#[test]
fn empty_record_parses_in_leading_position() {
    // `Oops { }` — an empty record literal. The disambiguator recognizes
    // the `{ }` (no first field) as a record because the `no_record_literal`
    // restriction is clear in expression position.
    let out = parse_expr_str("Oops { }");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let r = first_expr_child(&out);
    assert_eq!(r.kind, SyntaxKind::RecordExpr);
    let list = find_first(r, SyntaxKind::RecordExprFieldList).expect("RecordExprFieldList");
    assert_eq!(child_count(list, SyntaxKind::RecordExprField), 0);
}

#[test]
fn empty_record_parses_in_call_argument() {
    // The gap-2 shape: an empty record literal as a call argument —
    // `Panic::raise(SomeError { }, hint)`. Previously this emitted E0050
    // (the `{` after the path closed the arg list early) plus an E0036
    // cascade. The arg list clears the record restriction, so `SomeError { }`
    // is now recognized as an empty record.
    let out = parse_expr_str("Panic::raise(SomeError { }, hint)");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let call = first_expr_child(&out);
    assert_eq!(call.kind, SyntaxKind::CallExpr);
    assert!(find_first(call, SyntaxKind::RecordExpr).is_some());
}

#[test]
fn empty_record_mid_argument_list_parses() {
    // `g(a, Foo {}, b)` — empty record between other arguments; the arg
    // loop recovers cleanly past it.
    let out = parse_expr_str("g(a, Foo {}, b)");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let call = first_expr_child(&out);
    assert_eq!(call.kind, SyntaxKind::CallExpr);
    assert!(find_first(call, SyntaxKind::RecordExpr).is_some());
}

#[test]
fn empty_if_body_does_not_become_record() {
    // The reason the restriction is position-scoped, not global: an empty
    // `{ }` after a path in control-flow-head position is the body brace,
    // not an empty record. `if c { } else { }` must keep both block bodies.
    let src = "mod M\nfn f() { if c { } else { } }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    assert!(find_first(&out.tree, SyntaxKind::IfExpr).is_some());
    assert!(
        find_first(&out.tree, SyntaxKind::RecordExpr).is_none(),
        "empty if/else body wrongly wrapped in RecordExpr"
    );
}

#[test]
fn empty_while_and_for_bodies_do_not_become_record() {
    // MA1.1: `while` carries its mandatory `<N>` bound.
    for src in [
        "mod M\nfn f() { while<4> c { } }\n",
        "mod M\nfn f() { for x in xs { } }\n",
    ] {
        let out = parse_str(src);
        assert!(
            out.diagnostics.is_empty(),
            "src={src:?} diags={:?}",
            out.diagnostics
        );
        assert!(
            find_first(&out.tree, SyntaxKind::RecordExpr).is_none(),
            "empty loop body wrongly wrapped in RecordExpr ({src:?})"
        );
    }
}

#[test]
fn empty_record_in_call_inside_if_head_parses() {
    // The argument list clears the head restriction even while the `if`
    // condition is being parsed: `if f(Oops {}) { }` — the `Oops {}` is a
    // record argument, the trailing `{ }` is the if-body.
    let src = "mod M\nfn f() { if g(Oops {}) { } }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    assert!(find_first(&out.tree, SyntaxKind::IfExpr).is_some());
    assert!(
        find_first(&out.tree, SyntaxKind::RecordExpr).is_some(),
        "Oops {{}} argument should be a RecordExpr"
    );
}

// -- Pun-shorthand is disabled by design ------------------------------

#[test]
fn pun_shorthand_does_not_open_record_literal() {
    // `Point { x }` — first non-trivia is `x`, second is `}`. The
    // disambiguator requires `Ident :`, so the brace is NOT taken as
    // a record literal. In standalone expression position the trailing
    // brace then falls through to the block-as-primary slot, which
    // produces a second top-level node — the parser ends up with two
    // expressions where only one was allowed, and the slice-10
    // expression test seam wraps the leftover under an Error node.
    // The point of this test is that no RecordExpr is produced.
    let out = parse_expr_str("Point { x }");
    assert!(
        !out.diagnostics.iter().any(|d| d.code == "E0077"),
        "E0077 should not fire — the brace was not taken as a record literal"
    );
    assert!(
        find_first(&out.tree, SyntaxKind::RecordExpr).is_none(),
        "pun shorthand wrongly opened a RecordExpr"
    );
}

#[test]
fn multi_field_pun_shorthand_does_not_open_record_literal() {
    // `Point { x, y }` — first is `x`, second is `,` (not `:`). The
    // disambiguator's first-field check fails. Same outcome as the
    // single-pun case.
    let out = parse_expr_str("Point { x, y }");
    assert!(
        find_first(&out.tree, SyntaxKind::RecordExpr).is_none(),
        "multi-field pun shorthand wrongly opened a RecordExpr"
    );
}

// -- Diagnostics ------------------------------------------------------

#[test]
fn unterminated_record_emits_e0076() {
    // `Point { x: 1,` — the trailing comma disposes the first field, so
    // the disambiguator classifies the brace as a record literal. The
    // field-list loop then hits EOF after consuming the comma and the
    // "at_eof" branch emits E0076. (The bare `Point { x: 1` case stops
    // at EOF *during* the field-value scan; the disambiguator
    // conservatively returns false and the outer production owns the
    // recovery — by design, so a half-typed brace isn't wrongly
    // committed to a record-literal parse.)
    let out = parse_expr_str("Point { x: 1,");
    assert!(codes(&out).contains(&"E0076"), "codes={:?}", codes(&out));
}

#[test]
fn missing_colon_in_field_emits_e0077() {
    // `Point { x: 1, y 2 }` — the second field has no `:`. The
    // lookahead saw `x: 1, y 2 }` and classified the brace as a
    // record literal (because of the first `x: 1`). The per-field
    // parse then hits `y` without a `:` and emits E0077.
    let out = parse_expr_str("Point { x: 1, y 2 }");
    assert!(codes(&out).contains(&"E0077"), "codes={:?}", codes(&out));
}

#[test]
fn stray_token_in_field_position_emits_e0078() {
    // `Point { x: 1, 7 }` — after the first field's comma the loop
    // expects a field-name Ident or `}`, but finds `7`. The slot-
    // specific E0078 fires, the stray token is wrapped in Error, the
    // loop resumes.
    let out = parse_expr_str("Point { x: 1, 7 }");
    assert!(codes(&out).contains(&"E0078"), "codes={:?}", codes(&out));
}

#[test]
fn record_inside_fn_body_parses_in_production_path() {
    // The production-level entry point (parse_str → parse_block_body
    // → parse_expr → parse_primary → path → postfix → record literal)
    // must agree with the expression-only seam. Catches regressions
    // where the record literal is only wired through one path.
    let src = "mod M\nfn make_point() -> Point { Point { x: 1, y: 2 } }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    assert!(find_first(&out.tree, SyntaxKind::RecordExpr).is_some());
}

// -- Byte-completeness ------------------------------------------------

#[test]
fn record_tree_is_byte_complete() {
    for src in [
        "Point { x: 1 }",
        "Point { x: 1, y: 2 }",
        "Point { x: 1, y: 2, }",
        "Foo::Bar { x: 1 }",
        "Outer { inner: Inner { x: 1 } }",
        "update(Point { x: 1, y: 2 })",
        "[Point { x: 1 }, Point { x: 2 }]",
        "Point { x: 1 } == p",
        "Point { x: 1 }.x",
        "R { f: (n: Int) => n + 1, xs: [1, 2, 3] }",
    ] {
        let out = parse_expr_str(src);
        assert_eq!(
            ck_syntax::cst_to_source(&out.tree, src),
            src,
            "round-trip failed for {src:?}"
        );
    }
}
