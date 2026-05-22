//! Slice-11 block-production tests.
//!
//! Slice 11 wires the slice-10 Pratt expression parser into `parse_block`
//! and adds `Block` as a primary so nested blocks (`{ { 1 } }`) and
//! block-as-expression are first-class. These tests exercise the new
//! production directly through `parse_str` (a real `fn` decl wrapper);
//! the slice-10 expression seam is still covered separately in
//! `tests/expr.rs`. Round-trip / byte-completeness for block-bearing
//! programs is in `tests/mod.rs::parsed_cst_round_trips_to_input`.

use super::*;
use ck_lex::SyntaxKind;

/// Walk into the first `Block` under the first `FnDecl` for the given
/// source. Most slice-11 assertions are about the contents of that
/// block, so isolating the lookup keeps the per-test body small.
fn first_block(out: &ParseOutput) -> &SyntaxNode {
    let f = find_first(&out.tree, SyntaxKind::FnDecl).expect("FnDecl");
    find_first(f, SyntaxKind::Block).expect("Block")
}

// -- Empty / trailing-expression shape --------------------------------

#[test]
fn empty_block_has_only_braces() {
    let out = parse_str("mod M\nfn f() {}\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let block = first_block(&out);
    // Empty block has no node children — only the two brace tokens.
    let nodes: usize = block
        .children
        .iter()
        .filter(|c| matches!(c, ck_syntax::SyntaxChild::Node(_)))
        .count();
    assert_eq!(nodes, 0);
}

#[test]
fn block_with_literal_trailing_expression_parses() {
    let out = parse_str("mod M\nfn f() { 42 }\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let block = first_block(&out);
    let lit = find_first(block, SyntaxKind::Literal).expect("Literal");
    let tokens: Vec<_> = lit
        .children
        .iter()
        .filter_map(|c| match c {
            ck_syntax::SyntaxChild::Token(t) => Some(t.kind),
            ck_syntax::SyntaxChild::Node(_) => None,
        })
        .collect();
    assert!(tokens.contains(&SyntaxKind::IntLit));
}

#[test]
fn block_with_path_trailing_expression_parses() {
    let out = parse_str("mod M\nfn f() { x }\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let block = first_block(&out);
    assert!(find_first(block, SyntaxKind::PathExpr).is_some());
}

#[test]
fn block_with_binary_trailing_expression_parses() {
    let out = parse_str("mod M\nfn add(x: Int, y: Int) -> Int { x + y }\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let block = first_block(&out);
    let bin = find_first(block, SyntaxKind::BinaryExpr).expect("BinaryExpr");
    assert_eq!(
        bin.children
            .iter()
            .filter(|c| matches!(c, ck_syntax::SyntaxChild::Token(t) if t.kind == SyntaxKind::Plus))
            .count(),
        1
    );
}

#[test]
fn block_with_call_trailing_expression_parses() {
    let out = parse_str("mod M\nfn f() { File::write(p, b) }\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let block = first_block(&out);
    let call = find_first(block, SyntaxKind::CallExpr).expect("CallExpr");
    let args = find_first(call, SyntaxKind::ArgList).expect("ArgList");
    let arg_nodes: usize = args
        .children
        .iter()
        .filter(|c| matches!(c, ck_syntax::SyntaxChild::Node(n) if !matches!(n.kind, SyntaxKind::Error)))
        .count();
    assert_eq!(arg_nodes, 2);
}

// -- Block as primary -------------------------------------------------

#[test]
fn nested_block_is_a_primary_expression() {
    // The outer block holds a `Block` directly as its trailing expression
    // — block-as-primary is what makes `{ { 1 } }` parse cleanly without
    // the slice-7 brace-balancing placeholder.
    let out = parse_str("mod M\nfn f() { { 1 } }\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let outer = first_block(&out);
    let inner_blocks: Vec<_> = outer
        .children
        .iter()
        .filter_map(|c| match c {
            ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::Block => Some(n),
            _ => None,
        })
        .collect();
    assert_eq!(
        inner_blocks.len(),
        1,
        "expected exactly one direct nested Block"
    );
    assert!(find_first(inner_blocks[0], SyntaxKind::Literal).is_some());
}

#[test]
fn block_inside_paren_is_a_primary() {
    // Block-as-primary composes with the existing ParenExpr primary:
    // `({ 1 })` parses as a ParenExpr wrapping a Block wrapping a Literal.
    let out = parse_str("mod M\nfn f() { ({ 1 }) }\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let block = first_block(&out);
    let paren = find_first(block, SyntaxKind::ParenExpr).expect("ParenExpr");
    let inner = find_first(paren, SyntaxKind::Block).expect("inner Block");
    assert!(find_first(inner, SyntaxKind::Literal).is_some());
}

// -- Error recovery ---------------------------------------------------

#[test]
fn block_with_trailing_junk_emits_e0036_once() {
    // After the trailing expression, an extra token before `}` triggers
    // one E0036 — the close-brace failure — and the junk lands under an
    // Error region so the outer brace stays a direct child of `Block`.
    let out = parse_str("mod M\nfn f() { 1 stray }\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    let e0036s: usize = codes.iter().filter(|c| **c == "E0036").count();
    assert_eq!(e0036s, 1, "codes={codes:?}");
    let block = first_block(&out);
    assert!(find_first(block, SyntaxKind::Error).is_some());
}

#[test]
fn block_recovers_into_next_decl() {
    // A block with garbage between the expression and the close must not
    // swallow the *next* top-level declaration. The outer block consumes
    // up to its own matching `}`, and the second `fn` parses cleanly.
    let out = parse_str("mod M\nfn a() { 1 stray }\nfn b() {}\n");
    let fns: usize = out
        .tree
        .children
        .iter()
        .filter(|c| matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::FnDecl))
        .count();
    assert_eq!(fns, 2);
}

#[test]
fn unterminated_block_at_eof_emits_e0036() {
    // EOF before `}` — the diagnostic is the same E0036 (block close
    // failure) as the trailing-junk case; both are unterminated-block
    // failures, distinguished only by what kept the close from arriving.
    let out = parse_str("mod M\nfn f() {\n  1\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0036"), "codes={codes:?}");
}

#[test]
fn empty_block_at_eof_emits_e0036() {
    // The empty-block fast path also has to handle EOF: an immediate
    // EOF after `{` produces one E0036.
    let out = parse_str("mod M\nfn f() {");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0036"), "codes={codes:?}");
}

// -- Byte-completeness across block shapes ----------------------------

#[test]
fn block_tree_is_byte_complete() {
    for src in [
        "mod M\nfn f() {}\n",
        "mod M\nfn f() { 42 }\n",
        "mod M\nfn f() { x + y }\n",
        "mod M\nfn f() { { 1 } }\n",
        "mod M\nfn f() { ({ 1 }) }\n",
        "mod M\nfn f() { File::write(p, b) }\n",
        "mod M\nfn f() { 1 stray }\n",
        "mod M\nfn f() {\n  1\n",
        "mod M\nfn f() {",
    ] {
        let out = parse_str(src);
        let rendered = ck_syntax::cst_to_source(&out.tree, src);
        assert_eq!(rendered, src, "round-trip failed for {src:?}");
    }
}
