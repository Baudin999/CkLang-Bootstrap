//! Slice-21 `if` / `else` expression tests.
//!
//! Covers the four shapes the grammar generates (`if c { b }`, `if c
//! { b } else { e }`, `if c1 { b1 } else if c2 { b2 } else { b3 }`,
//! arbitrary-depth `else if` chains), composition with the slice-10
//! Pratt operators and every primary that came before (block / call /
//! member / index / list / record / lambda), the two new diagnostics
//! (E0080, E0081), and the byte-completeness contract via the
//! production-level `parse_str` path. Tests use both the slice-10
//! `#[cfg(test)]` expression seam (where the `if` is the standalone
//! primary) and the production-level path (where the `if` sits in a fn
//! body) — proving both entry points see the same CST shape.
//!
//! Note: condition parses via `parse_expr(0)`, which means a leading
//! `Path { ... }` condition still triggers slice-19's record-literal
//! disambiguator. `if x { 1 }` keeps `x` as the condition (the
//! disambiguator rejects the brace because `1` is not `Ident :`); a
//! shape like `if Point { y: T } { ... }` is a record literal as the
//! condition — same limitation `match` and `for` carry today, deferred
//! to the design-level conversation referenced in
//! `record_expr.rs::at_record_expr_start`.

use super::*;
use crate::expr::parse_expression;
use ck_lex::SyntaxKind;

fn parse_expr_str(src: &str) -> ParseOutput {
    parse_expression(FileId(0), lex(FileId(0), src))
}

fn first_if(out: &ParseOutput) -> &SyntaxNode {
    find_first(&out.tree, SyntaxKind::IfExpr).expect("IfExpr")
}

fn codes(out: &ParseOutput) -> Vec<&'static str> {
    out.diagnostics.iter().map(|d| d.code).collect()
}

fn child_kinds(node: &SyntaxNode) -> Vec<SyntaxKind> {
    node.children
        .iter()
        .filter_map(|c| match c {
            ck_syntax::SyntaxChild::Node(n) => Some(n.kind),
            ck_syntax::SyntaxChild::Token(_) => None,
        })
        .collect()
}

fn count_if_exprs(node: &SyntaxNode) -> usize {
    let mut n = usize::from(node.kind == SyntaxKind::IfExpr);
    for child in &node.children {
        if let ck_syntax::SyntaxChild::Node(c) = child {
            n += count_if_exprs(c);
        }
    }
    n
}

// -- Happy paths via the expression test seam -------------------------

#[test]
fn if_without_else_parses() {
    let out = parse_expr_str("if c { 1 }");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let ife = first_if(&out);
    assert_eq!(ife.kind, SyntaxKind::IfExpr);
    assert!(find_first(ife, SyntaxKind::PathExpr).is_some());
    assert!(find_first(ife, SyntaxKind::Block).is_some());
    // No else.
    assert!(
        !child_kinds(ife).contains(&SyntaxKind::ElseBranch),
        "kinds={:?}",
        child_kinds(ife)
    );
}

#[test]
fn if_with_else_parses() {
    let out = parse_expr_str("if c { 1 } else { 2 }");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let ife = first_if(&out);
    let eb = find_first(ife, SyntaxKind::ElseBranch).expect("ElseBranch");
    // Else-branch's body is a Block, not a nested IfExpr.
    assert!(find_first(eb, SyntaxKind::Block).is_some());
    assert!(find_first(eb, SyntaxKind::IfExpr).is_none());
}

#[test]
fn if_else_if_else_parses_as_nested_if() {
    // `if c1 { 1 } else if c2 { 2 } else { 3 }` — the `else if` chain
    // falls out as a nested IfExpr inside the outer ElseBranch.
    let out = parse_expr_str("if c1 { 1 } else if c2 { 2 } else { 3 }");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let outer = first_if(&out);
    let outer_else = find_first(outer, SyntaxKind::ElseBranch).expect("outer ElseBranch");
    let inner = find_first(outer_else, SyntaxKind::IfExpr).expect("inner IfExpr");
    // The inner if has its own ElseBranch holding the final block.
    let inner_else = find_first(inner, SyntaxKind::ElseBranch).expect("inner ElseBranch");
    assert!(find_first(inner_else, SyntaxKind::Block).is_some());
    assert!(find_first(inner_else, SyntaxKind::IfExpr).is_none());
}

#[test]
fn deeply_nested_else_if_chain_parses() {
    // Three-deep chain — recursion handles arbitrary depth, no special
    // `ElseIfBranch` kind.
    let out = parse_expr_str("if a { 1 } else if b { 2 } else if c { 3 } else { 4 }");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    // Count IfExpr nodes — should be 3 (outer + two `else if`s).
    assert_eq!(count_if_exprs(&out.tree), 3);
}

#[test]
fn if_with_binary_condition_parses() {
    // The condition slot is `parse_expr(0)`, so binary, call, path,
    // index, etc. all sit inside as a single child — proves the slot
    // does not accidentally terminate at a primary.
    let out = parse_expr_str("if a + b { 1 }");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let ife = first_if(&out);
    assert!(find_first(ife, SyntaxKind::BinaryExpr).is_some());
}

#[test]
fn if_with_call_condition_parses() {
    let out = parse_expr_str("if is_ready(x) { 1 }");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let ife = first_if(&out);
    assert!(find_first(ife, SyntaxKind::CallExpr).is_some());
}

#[test]
fn if_with_member_condition_parses() {
    let out = parse_expr_str("if parts.empty { 1 }");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let ife = first_if(&out);
    assert!(find_first(ife, SyntaxKind::MemberExpr).is_some());
}

#[test]
fn if_composes_with_binary_ops_as_primary() {
    // `if c { 1 } else { 2 } + n` — the if is a primary, so the binary
    // op folds at the outer Pratt level. The outer node is `+`, not the
    // if.
    let out = parse_expr_str("if c { 1 } else { 2 } + n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    // The first child under SourceFile is the BinaryExpr; the IfExpr is
    // its left operand.
    let first = out
        .tree
        .children
        .iter()
        .find_map(|c| match c {
            ck_syntax::SyntaxChild::Node(n) => Some(n.as_ref()),
            ck_syntax::SyntaxChild::Token(_) => None,
        })
        .expect("expression node");
    assert_eq!(first.kind, SyntaxKind::BinaryExpr);
    assert!(find_first(first, SyntaxKind::IfExpr).is_some());
}

#[test]
fn if_then_branch_with_trailing_expression_parses() {
    // Then-branch is a regular Block — trailing expression is the
    // implicit return value, mirrored on the else side.
    let out = parse_expr_str("if c { let x = 1; x } else { 0 }");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let ife = first_if(&out);
    // The then-block contains a LetStmt.
    let blocks: Vec<_> = ife
        .children
        .iter()
        .filter_map(|c| match c {
            ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::Block => Some(n.as_ref()),
            _ => None,
        })
        .collect();
    assert_eq!(
        blocks.len(),
        1,
        "then-branch is the only direct Block child"
    );
    assert!(find_first(blocks[0], SyntaxKind::LetStmt).is_some());
}

#[test]
fn nested_if_in_then_branch_parses() {
    // The then-branch's trailing expression is itself an if — the
    // block-as-primary form gets the inner if as its trailing slot for
    // free.
    let out = parse_expr_str("if a { if b { 1 } else { 2 } } else { 3 }");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    // Two IfExpr nodes: outer and nested-in-then.
    assert_eq!(count_if_exprs(&out.tree), 2);
}

// -- Diagnostics ------------------------------------------------------

#[test]
fn missing_then_brace_emits_e0080() {
    // `if c 1` — the condition parses as `c`, then the cursor is on a
    // non-`{` token, so E0080 fires.
    let out = parse_expr_str("if c 1");
    assert!(codes(&out).contains(&"E0080"), "codes={:?}", codes(&out));
}

#[test]
fn missing_then_brace_at_eof_emits_e0080() {
    // `if c` — EOF where the body brace should be.
    let out = parse_expr_str("if c");
    assert!(codes(&out).contains(&"E0080"), "codes={:?}", codes(&out));
}

#[test]
fn else_without_brace_or_if_emits_e0081() {
    // `if c { 1 } else 2` — after `else`, the cursor is on a non-`{`,
    // non-`if` token, so E0081 fires.
    let out = parse_expr_str("if c { 1 } else 2");
    assert!(codes(&out).contains(&"E0081"), "codes={:?}", codes(&out));
}

#[test]
fn else_at_eof_emits_e0081() {
    let out = parse_expr_str("if c { 1 } else");
    assert!(codes(&out).contains(&"E0081"), "codes={:?}", codes(&out));
}

#[test]
fn missing_then_brace_does_not_consume_else() {
    // If the then-brace is missing, the IfExpr closes early without
    // attempting to read an `else` — the stray `else` falls into the
    // surrounding recovery rather than getting mis-attached.
    let out = parse_expr_str("if c else { 2 }");
    let codes = codes(&out);
    assert!(codes.contains(&"E0080"), "codes={codes:?}");
    // The IfExpr does not contain an ElseBranch — the early-return
    // after E0080 guarantees this.
    let ife = first_if(&out);
    assert!(find_first(ife, SyntaxKind::ElseBranch).is_none());
}

// -- Production-path parity -------------------------------------------

#[test]
fn if_inside_fn_body_parses_in_production_path() {
    // The production-level entry point (parse_str → parse_block_body →
    // parse_expr → parse_primary → parse_if_expr) must agree with the
    // expression-only seam. Catches regressions where the if is only
    // wired in one of the two entry points.
    let src = "mod M\nfn f(c: Bool) -> Int { if c { 1 } else { 0 } }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    assert!(find_first(&out.tree, SyntaxKind::IfExpr).is_some());
}

#[test]
fn if_as_let_rhs_parses_in_production_path() {
    let src = "mod M\nfn f(c: Bool) -> Int { let r = if c { 1 } else { 0 }; r }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let ife = find_first(&out.tree, SyntaxKind::IfExpr).expect("IfExpr");
    assert!(find_first(ife, SyntaxKind::ElseBranch).is_some());
}

#[test]
fn if_without_else_inside_fn_body_parses_in_production_path() {
    // Mirrors the `if parts.empty { ... }` shape from
    // `docs/syntax.md` — no else, used for its side-effect block.
    let src = "mod M\nfn f(parts: List<Int>) { if parts.empty { let err = E; } }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let ife = find_first(&out.tree, SyntaxKind::IfExpr).expect("IfExpr");
    assert!(find_first(ife, SyntaxKind::ElseBranch).is_none());
}

// -- Byte-completeness ------------------------------------------------

#[test]
fn if_tree_is_byte_complete() {
    for src in [
        "if c { 1 }",
        "if c { 1 } else { 2 }",
        "if a + b { 1 } else { 0 }",
        "if c1 { 1 } else if c2 { 2 } else { 3 }",
        "if a { 1 } else if b { 2 } else if c { 3 } else { 4 }",
        "if c { let x = 1; x } else { 0 }",
        "if a { if b { 1 } else { 2 } } else { 3 }",
        "if c { 1 } else { 2 } + n",
        "if is_ready(x) { 1 }",
        "if parts.empty { 1 }",
    ] {
        let out = parse_expr_str(src);
        assert_eq!(
            ck_syntax::cst_to_source(&out.tree, src),
            src,
            "round-trip failed for {src:?}"
        );
    }
}
