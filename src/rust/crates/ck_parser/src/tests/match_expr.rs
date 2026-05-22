//! Slice-14 `match` expression tests.
//!
//! Match expressions ride on top of the slice-7 / slice-11 fn-body
//! infrastructure: every fixture wraps the match in a function so the
//! production path is exercised end-to-end. The pattern shapes exercised
//! here are the ones from `docs/syntax.md#list-patterns` and
//! `docs/syntax.md#pattern-guards-with-when`; cross-coverage with the
//! slice-13 pattern tests is intentional — slice 14 is the first
//! production caller for `when` guards and the first non-`let` caller
//! for the pattern grammar.

use super::*;
use ck_lex::SyntaxKind;

fn first_match(out: &ParseOutput) -> &SyntaxNode {
    find_first(&out.tree, SyntaxKind::MatchExpr).expect("MatchExpr")
}

fn codes(out: &ParseOutput) -> Vec<&'static str> {
    out.diagnostics.iter().map(|d| d.code).collect()
}

fn arms(m: &SyntaxNode) -> Vec<&SyntaxNode> {
    m.children
        .iter()
        .filter_map(|c| match c {
            ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::MatchArm => Some(n.as_ref()),
            _ => None,
        })
        .collect()
}

fn count_kind(node: &SyntaxNode, kind: SyntaxKind) -> usize {
    let mut count = usize::from(node.kind == kind);
    for c in &node.children {
        if let ck_syntax::SyntaxChild::Node(child) = c {
            count += count_kind(child, kind);
        }
    }
    count
}

// -- Happy paths ------------------------------------------------------

#[test]
fn empty_match_body_parses() {
    // An empty match body is syntactically well-formed; exhaustiveness is
    // a resolver / type-checker concern, not a parser concern.
    let out = parse_str("mod M\nfn f() { match x {} }\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let m = first_match(&out);
    assert!(arms(m).is_empty());
}

#[test]
fn match_with_ident_arm_parses() {
    let out = parse_str("mod M\nfn f() { match x { y -> 1 } }\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let m = first_match(&out);
    let arms = arms(m);
    assert_eq!(arms.len(), 1);
    assert!(find_first(arms[0], SyntaxKind::IdentPattern).is_some());
}

#[test]
fn match_with_multiple_arms_parses_no_commas() {
    // Canonical formatter style: no separators between arms.
    let src = "mod M\nfn f() { match x {\n  Some(y) -> y\n  None -> 0\n} }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let m = first_match(&out);
    assert_eq!(arms(m).len(), 2);
}

#[test]
fn match_with_multiple_arms_parses_trailing_commas() {
    // Trailing commas are accepted — same uniform "trailing comma OK"
    // rule as record fields / param lists / data variants.
    let src = "mod M\nfn f() { match x { Some(y) -> y, None -> 0, } }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let m = first_match(&out);
    assert_eq!(arms(m).len(), 2);
}

#[test]
fn match_arm_with_when_guard_parses() {
    let src = "mod M\nfn f() { match x { Some(y) when y -> y, None -> 0 } }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let m = first_match(&out);
    let arms = arms(m);
    assert_eq!(arms.len(), 2);
    // First arm has a guard; second does not.
    assert!(find_first(arms[0], SyntaxKind::WhenGuard).is_some());
    assert!(find_first(arms[1], SyntaxKind::WhenGuard).is_none());
}

#[test]
fn match_arm_guard_with_binary_expr_parses() {
    // The guard expression is a normal expression and composes with the
    // slice-10 Pratt operators. The `->` that follows is not in the
    // table (it's not infix), so the guard parse stops cleanly.
    let src = "mod M\nfn f() { match x { y when y > 0 -> y } }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let m = first_match(&out);
    let arms = arms(m);
    assert_eq!(arms.len(), 1);
    let guard = find_first(arms[0], SyntaxKind::WhenGuard).expect("WhenGuard");
    assert!(find_first(guard, SyntaxKind::BinaryExpr).is_some());
}

#[test]
fn match_arm_with_literal_pattern_parses() {
    let src = "mod M\nfn f() { match x { 0 -> z, 1 -> z } }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let m = first_match(&out);
    let arms = arms(m);
    assert_eq!(arms.len(), 2);
    assert!(find_first(arms[0], SyntaxKind::LiteralPattern).is_some());
}

#[test]
fn match_arm_with_wildcard_pattern_parses() {
    let src = "mod M\nfn f() { match x { Some(y) -> y, _ -> 0 } }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let m = first_match(&out);
    let arms = arms(m);
    assert_eq!(arms.len(), 2);
    assert!(find_first(arms[1], SyntaxKind::WildcardPattern).is_some());
}

#[test]
fn match_arm_with_list_pattern_parses() {
    // Doc example shape: `[] -> ...`, `[x, ..rest] -> ...`.
    let src = "mod M\nfn f() { match xs { [] -> a, [x, ..rest] -> b } }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let m = first_match(&out);
    let arms = arms(m);
    assert_eq!(arms.len(), 2);
    assert!(find_first(arms[0], SyntaxKind::ListPattern).is_some());
    assert!(find_first(arms[1], SyntaxKind::RestPattern).is_some());
}

#[test]
fn match_arm_with_type_assert_pattern_parses() {
    // Doc example: `s: String -> ...`. Slice 13's greedy `: TypeExpr`
    // suffix folds into a TypeAssertPattern before the arm's `->` is
    // reached.
    let src = "mod M\nfn f() { match x { s: String -> z } }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let m = first_match(&out);
    let arms = arms(m);
    assert_eq!(arms.len(), 1);
    assert!(find_first(arms[0], SyntaxKind::TypeAssertPattern).is_some());
}

#[test]
fn match_arm_body_is_an_expression() {
    // Arm body is any expression — calls, binary, etc.
    let src = "mod M\nfn f() { match x { Some(y) -> y + 1, None -> default(0) } }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let m = first_match(&out);
    let arms = arms(m);
    assert!(find_first(arms[0], SyntaxKind::BinaryExpr).is_some());
    assert!(find_first(arms[1], SyntaxKind::CallExpr).is_some());
}

#[test]
fn match_composes_as_pratt_primary() {
    // `match x {} + 1` — match is a primary, so the binary `+` wraps it.
    let src = "mod M\nfn f() { match x {} + 1 }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let bin = find_first(&out.tree, SyntaxKind::BinaryExpr).expect("BinaryExpr");
    assert!(find_first(bin, SyntaxKind::MatchExpr).is_some());
}

#[test]
fn match_as_block_trailing_expression_parses() {
    // A match expression in the block's trailing-expression slot.
    let src = "mod M\nfn f() -> Int { match x { Some(y) -> y, None -> 0 } }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    assert!(find_first(&out.tree, SyntaxKind::MatchExpr).is_some());
}

#[test]
fn match_with_member_scrutinee_parses() {
    // Postfix `.` on the scrutinee — `match req.body { ... }`. The
    // scrutinee runs through the slice-10 Pratt loop, so any expression
    // works.
    let src = "mod M\nfn f() { match req.body { _ -> 0 } }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let m = first_match(&out);
    assert!(find_first(m, SyntaxKind::MemberExpr).is_some());
}

#[test]
fn nested_match_in_arm_body_parses() {
    let src = "mod M\nfn f() { match x { Some(y) -> match y { _ -> 0 }, None -> 0 } }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    // Two MatchExpr nodes — outer + inner.
    assert_eq!(count_kind(&out.tree, SyntaxKind::MatchExpr), 2);
}

// -- Error recovery ---------------------------------------------------

#[test]
fn match_missing_open_brace_emits_e0061() {
    // Scrutinee parses, then no `{`. The arm body / `}` recovery is
    // taken over by the surrounding block.
    let src = "mod M\nfn f() { match x }\n";
    let out = parse_str(src);
    assert!(codes(&out).contains(&"E0061"), "codes={:?}", codes(&out));
}

#[test]
fn match_unterminated_body_emits_e0062() {
    let src = "mod M\nfn f() { match x { Some(y) -> y\n";
    let out = parse_str(src);
    assert!(codes(&out).contains(&"E0062"), "codes={:?}", codes(&out));
}

#[test]
fn match_arm_missing_arrow_emits_e0063() {
    let src = "mod M\nfn f() { match x { Some(y) y } }\n";
    let out = parse_str(src);
    assert!(codes(&out).contains(&"E0063"), "codes={:?}", codes(&out));
}

#[test]
fn match_arm_missing_arrow_after_guard_emits_e0063() {
    let src = "mod M\nfn f() { match x { Some(y) when y y } }\n";
    let out = parse_str(src);
    assert!(codes(&out).contains(&"E0063"), "codes={:?}", codes(&out));
}

#[test]
fn match_body_stray_token_emits_e0062() {
    // A non-pattern-start token where an arm should start (a `,` with
    // no preceding arm). The recovery wraps the offending token in an
    // Error and keeps scanning.
    let src = "mod M\nfn f() { match x { , Some(y) -> y } }\n";
    let out = parse_str(src);
    assert!(codes(&out).contains(&"E0062"), "codes={:?}", codes(&out));
}

// -- Byte-completeness across match shapes ----------------------------

#[test]
fn match_tree_is_byte_complete() {
    for src in [
        // happy paths
        "mod M\nfn f() { match x {} }\n",
        "mod M\nfn f() { match x { y -> 1 } }\n",
        "mod M\nfn f() { match x {\n  Some(y) -> y\n  None -> 0\n} }\n",
        "mod M\nfn f() { match x { Some(y) -> y, None -> 0, } }\n",
        "mod M\nfn f() { match x { Some(y) when y -> y, None -> 0 } }\n",
        "mod M\nfn f() { match x { y when y > 0 -> y } }\n",
        "mod M\nfn f() { match x { 0 -> z, 1 -> z } }\n",
        "mod M\nfn f() { match x { Some(y) -> y, _ -> 0 } }\n",
        "mod M\nfn f() { match xs { [] -> a, [x, ..rest] -> b } }\n",
        "mod M\nfn f() { match x { s: String -> z } }\n",
        "mod M\nfn f() { match x { Some(y) -> y + 1, None -> default(0) } }\n",
        "mod M\nfn f() { match x {} + 1 }\n",
        "mod M\nfn f() -> Int { match x { Some(y) -> y, None -> 0 } }\n",
        "mod M\nfn f() { match req.body { _ -> 0 } }\n",
        "mod M\nfn f() { match x { Some(y) -> match y { _ -> 0 }, None -> 0 } }\n",
        // error recoveries — round-trip must still hold per the
        // lossless-CST contract.
        "mod M\nfn f() { match x }\n",
        "mod M\nfn f() { match x { Some(y) -> y\n",
        "mod M\nfn f() { match x { Some(y) y } }\n",
        "mod M\nfn f() { match x { Some(y) when y y } }\n",
        "mod M\nfn f() { match x { , Some(y) -> y } }\n",
    ] {
        let out = parse_str(src);
        let rendered = ck_syntax::cst_to_source(&out.tree, src);
        assert_eq!(rendered, src, "round-trip failed for {src:?}");
    }
}
