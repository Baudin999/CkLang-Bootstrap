//! Slice-22 + MA1.1 `while` expression tests.
//!
//! MA1.1 made the iteration bound MANDATORY (`while<N> c { b }` — the
//! iterative twin of `rec<N>`; `decisions-scheduler-model.md` "Loops"):
//! every happy-path shape here carries a bound, the bound wraps in a
//! `WhileBound` CST node the resolver reads `N` off, and the bare-`while`
//! / malformed-bound diagnostics (E0123–E0125) have their own section.
//!
//! Covers the shapes the grammar generates (`while<N> c { b }`,
//! `while<N> c { b1; b2 }`), composition with the slice-10 Pratt operators
//! and every primary that came before (block / call / member / index /
//! list / record / lambda / if), the one new diagnostic (E0082), and
//! the byte-completeness contract via the production-level `parse_str`
//! path. Tests use both the slice-10 `#[cfg(test)]` expression seam
//! (where the `while` is the standalone primary) and the production-
//! level path (where the `while` sits in a fn body) — proving both
//! entry points see the same CST shape.
//!
//! Note: condition parses via `parse_expr(0)`, which means a leading
//! `Path { ... }` condition still triggers slice-19's record-literal
//! disambiguator. `while x { 1 }` keeps `x` as the condition (the
//! disambiguator rejects the brace because `1` is not `Ident :`); a
//! shape like `while Point { y: T } { ... }` is a record literal as
//! the condition — same limitation `if` / `match` / `for` carry today,
//! deferred to the design-level conversation referenced in
//! `record_expr.rs::at_record_expr_start`.

use super::*;
use crate::expr::parse_expression;
use ck_lex::SyntaxKind;

fn parse_expr_str(src: &str) -> ParseOutput {
    parse_expression(FileId(0), lex(FileId(0), src))
}

fn first_while(out: &ParseOutput) -> &SyntaxNode {
    find_first(&out.tree, SyntaxKind::WhileExpr).expect("WhileExpr")
}

fn codes(out: &ParseOutput) -> Vec<&'static str> {
    out.diagnostics.iter().map(|d| d.code).collect()
}

fn count_while_exprs(node: &SyntaxNode) -> usize {
    let mut n = usize::from(node.kind == SyntaxKind::WhileExpr);
    for child in &node.children {
        if let ck_syntax::SyntaxChild::Node(c) = child {
            n += count_while_exprs(c);
        }
    }
    n
}

// -- Happy paths via the expression test seam -------------------------

#[test]
fn while_with_path_condition_parses() {
    let out = parse_expr_str("while<8> c { 1 }");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let w = first_while(&out);
    assert_eq!(w.kind, SyntaxKind::WhileExpr);
    assert!(find_first(w, SyntaxKind::PathExpr).is_some());
    assert!(find_first(w, SyntaxKind::Block).is_some());
}

#[test]
fn while_with_binary_condition_parses() {
    // The condition slot is `parse_expr(0)`, so binary, call, path,
    // index, etc. all sit inside as a single child — proves the slot
    // does not accidentally terminate at a primary.
    let out = parse_expr_str("while<8> a + b { 1 }");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let w = first_while(&out);
    assert!(find_first(w, SyntaxKind::BinaryExpr).is_some());
}

#[test]
fn while_with_call_condition_parses() {
    let out = parse_expr_str("while<8> is_ready(x) { step() }");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let w = first_while(&out);
    assert!(find_first(w, SyntaxKind::CallExpr).is_some());
}

#[test]
fn while_with_member_condition_parses() {
    let out = parse_expr_str("while<8> parts.has_more { 1 }");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let w = first_while(&out);
    assert!(find_first(w, SyntaxKind::MemberExpr).is_some());
}

#[test]
fn while_body_with_statements_parses() {
    // Body is a regular Block — multiple statements followed by a
    // trailing expression parse with zero new code.
    let out = parse_expr_str("while<8> c { let x = 1; step(x) }");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let w = first_while(&out);
    let block = find_first(w, SyntaxKind::Block).expect("Block");
    assert!(find_first(block, SyntaxKind::LetStmt).is_some());
}

#[test]
fn nested_while_in_body_parses() {
    // The body's trailing expression is itself a `while` — the
    // block-as-primary form gets the inner `while` as its trailing slot
    // for free.
    let out = parse_expr_str("while<8> a { while<4> b { 1 } }");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    assert_eq!(count_while_exprs(&out.tree), 2);
}

#[test]
fn if_in_while_condition_parses() {
    // `if` is a primary, so a `while` condition can be an if-expression
    // for free — proves the two primaries compose without
    // slot-specific code.
    let out = parse_expr_str("while<8> if cold { false } else { true } { step() }");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let w = first_while(&out);
    assert!(find_first(w, SyntaxKind::IfExpr).is_some());
}

// -- The `<N>` bound slot (MA1.1) --------------------------------------

#[test]
fn while_bound_wraps_in_a_while_bound_node() {
    // `while<8> c { 1 }` — the `< 8 >` marker is one `WhileBound` node
    // (the `RecBound` shape), and the bound literal sits inside it.
    let out = parse_expr_str("while<8> c { 1 }");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let w = first_while(&out);
    let bound = find_first(w, SyntaxKind::WhileBound).expect("WhileBound");
    assert!(
        bound
            .children
            .iter()
            .any(|c| matches!(c, ck_syntax::SyntaxChild::Token(t) if t.kind == SyntaxKind::IntLit)),
        "the bound literal is a token child of the WhileBound node",
    );
}

#[test]
fn while_bound_reads_back_through_the_ast_wrapper() {
    // The `ck_syntax::WhileExpr` wrapper reads `N` back off the marker —
    // the `recursion_depth` reader shape the resolver's lowering uses.
    let src = "while<64> c { 1 }";
    let out = parse_expr_str(src);
    let w = ck_syntax::WhileExpr::from_node(first_while(&out)).expect("wrapper");
    assert_eq!(w.bound(src), Some(64));
    assert!(w.condition().is_some(), "condition node found");
    assert!(w.body().is_some(), "body block found");
}

#[test]
fn bare_while_emits_e0123() {
    // No `<N>` after the keyword — the hard bare-`while` error. There is
    // no unbounded loop construct; the loop still recovers (condition +
    // body parse) so later stages stay total.
    let out = parse_expr_str("while c { 1 }");
    assert!(codes(&out).contains(&"E0123"), "codes={:?}", codes(&out));
    let w = first_while(&out);
    assert!(
        find_first(w, SyntaxKind::Block).is_some(),
        "recovery still parses the body"
    );
}

#[test]
fn bare_while_with_comparison_condition_emits_e0123_not_a_bound() {
    // `while x < 3 { 1 }` — the `<` here belongs to the CONDITION, not a
    // bound: the bound slot opens only DIRECTLY after the keyword, so this
    // is a bare `while` (E0123) whose condition is the comparison.
    let out = parse_expr_str("while x < 3 { 1 }");
    assert!(codes(&out).contains(&"E0123"), "codes={:?}", codes(&out));
    let w = first_while(&out);
    assert!(
        find_first(w, SyntaxKind::WhileBound).is_none(),
        "no bound node is fabricated"
    );
    assert!(find_first(w, SyntaxKind::BinaryExpr).is_some());
}

#[test]
fn missing_bound_literal_emits_e0124() {
    // `while<> c { 1 }` — the `<` opened the bound but no integer follows.
    let out = parse_expr_str("while<> c { 1 }");
    assert!(codes(&out).contains(&"E0124"), "codes={:?}", codes(&out));
}

#[test]
fn unclosed_bound_emits_e0125() {
    // `while<8 c { 1 }` — the bound literal parsed but the `>` is missing.
    let out = parse_expr_str("while<8 c { 1 }");
    assert!(codes(&out).contains(&"E0125"), "codes={:?}", codes(&out));
}

// -- Diagnostics ------------------------------------------------------

#[test]
fn missing_body_brace_emits_e0082() {
    // `while c 1` — the condition parses as `c`, then the cursor is on
    // a non-`{` token, so E0082 fires.
    let out = parse_expr_str("while<8> c 1");
    assert!(codes(&out).contains(&"E0082"), "codes={:?}", codes(&out));
}

#[test]
fn missing_body_brace_at_eof_emits_e0082() {
    // `while c` — EOF where the body brace should be.
    let out = parse_expr_str("while<8> c");
    assert!(codes(&out).contains(&"E0082"), "codes={:?}", codes(&out));
}

// -- Production-path parity -------------------------------------------

#[test]
fn while_inside_fn_body_parses_in_production_path() {
    // The production-level entry point (parse_str → parse_block_body →
    // parse_expr → parse_primary → parse_while_expr) must agree with
    // the expression-only seam. Catches regressions where the `while`
    // is only wired in one of the two entry points.
    let src = "mod M\nfn f(c: Bool) { while<8> c { step() } }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    assert!(find_first(&out.tree, SyntaxKind::WhileExpr).is_some());
}

#[test]
fn while_as_let_rhs_parses_in_production_path() {
    let src = "mod M\nfn f(c: Bool) { let _ = while<8> c { step() }; }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    assert!(find_first(&out.tree, SyntaxKind::WhileExpr).is_some());
}

#[test]
fn while_with_member_condition_in_production_path() {
    // Mirrors the brace-free condition contract: the lexer sees no
    // disambiguator, the parser composes member-access with the
    // body-brace boundary cleanly.
    let src = "mod M\nfn drain(parts: List<Int>) { while<8> parts.has_more { step() } }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let w = find_first(&out.tree, SyntaxKind::WhileExpr).expect("WhileExpr");
    assert!(find_first(w, SyntaxKind::MemberExpr).is_some());
}

// -- Byte-completeness ------------------------------------------------

#[test]
fn while_tree_is_byte_complete() {
    for src in [
        "while<8> c { 1 }",
        "while<8> a + b { 1 }",
        "while<8> is_ready(x) { step() }",
        "while<8> parts.has_more { 1 }",
        "while<8> c { let x = 1; step(x) }",
        "while<8> a { while<4> b { 1 } }",
        "while<8> if cold { false } else { true } { step() }",
    ] {
        let out = parse_expr_str(src);
        assert_eq!(
            ck_syntax::cst_to_source(&out.tree, src),
            src,
            "round-trip failed for {src:?}"
        );
    }
}
