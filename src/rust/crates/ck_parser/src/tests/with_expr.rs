//! Tests for the `with` operator (record copy-override / projection,
//! docs/records.md), the empty-literal turbofish (`{}::<T>`, the universal
//! pin on an empty record / map literal), and the data-variant turbofish
//! slot (`AdminRole::<Admin>`, variant-shape lock 2026-05-29). Part of the
//! type-declaration slice.

use super::*;
use ck_lex::SyntaxKind;

// -- `with` -----------------------------------------------------------

#[test]
fn with_override_record_literal_rhs_parses() {
    // `rows[id] with { done: true }` — the override form; the right
    // operand is a path-less record literal.
    let out = parse_str("mod M\nfn f() {\n  p with { done: true }\n}\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let w = find_first(&out.tree, SyntaxKind::WithExpr).expect("WithExpr");
    assert!(find_first(w, SyntaxKind::RecordExpr).is_some());
}

#[test]
fn with_projection_value_rhs_parses() {
    // `{}::<Admin> with u` — projection: an empty-literal-turbofish target
    // and a plain value source.
    let out = parse_str("mod M\nfn f() {\n  {}::<Admin> with u\n}\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let w = find_first(&out.tree, SyntaxKind::WithExpr).expect("WithExpr");
    // The target is a RecordExpr (empty) carrying a Turbofish.
    let rec = find_first(w, SyntaxKind::RecordExpr).expect("RecordExpr target");
    assert!(find_first(rec, SyntaxKind::Turbofish).is_some());
}

#[test]
fn with_chains_left_associative() {
    let out = parse_str("mod M\nfn f() {\n  p with q with r\n}\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    // Two `with` operators → two nested WithExpr nodes.
    assert_eq!(
        count_kind(&out.tree, SyntaxKind::WithExpr),
        2,
        "expected two nested WithExpr nodes"
    );
}

// -- `with mut` (MA3c-2a) ----------------------------------------------

#[test]
fn with_mut_bare_expression_rhs_parses() {
    // `count with mut count + 1;` — the in-place mutation form
    // (docs/syntax.md · Mutation): the `mut` keyword after `with` selects
    // `WithMutExpr`, and the RHS folds the whole arithmetic expression
    // (`with` binds looser than `+`).
    let out = parse_str("mod M\nfn f() {\n  count with mut count + 1;\n}\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let w = find_first(&out.tree, SyntaxKind::WithMutExpr).expect("WithMutExpr");
    assert!(
        find_first(w, SyntaxKind::BinaryExpr).is_some(),
        "the RHS is the whole `count + 1`"
    );
    assert_eq!(count_kind(&out.tree, SyntaxKind::WithExpr), 0);
}

#[test]
fn with_without_mut_stays_a_with_expr() {
    // The lookahead must not misfire: plain `with` keeps its node kind.
    let out = parse_str("mod M\nfn f() {\n  p with q\n}\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    assert_eq!(count_kind(&out.tree, SyntaxKind::WithExpr), 1);
    assert_eq!(count_kind(&out.tree, SyntaxKind::WithMutExpr), 0);
}

#[test]
fn with_mut_tree_is_byte_complete() {
    let src = "mod M\nfn f() {\n  count with mut count + 1;\n}\n";
    let out = parse_str(src);
    assert_eq!(covered_bytes(&out.tree), src.len(), "byte-incomplete");
    assert_eq!(ck_syntax::cst_to_source(&out.tree, src), src);
}

// -- Empty-literal turbofish ------------------------------------------

#[test]
fn empty_literal_turbofish_parses() {
    let out = parse_str("mod M\nfn f() {\n  {}::<Admin>\n}\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let rec = find_first(&out.tree, SyntaxKind::RecordExpr).expect("RecordExpr");
    assert!(find_first(rec, SyntaxKind::Turbofish).is_some());
    assert!(find_first(rec, SyntaxKind::RecordExprFieldList).is_some());
}

#[test]
fn bare_empty_braces_stay_a_block() {
    // `{}` with no turbofish is still an empty Block, not a record literal.
    let out = parse_str("mod M\nfn f() {\n  {}\n}\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let f = find_first(&out.tree, SyntaxKind::FnDecl).expect("FnDecl");
    // The fn body is a Block; its trailing expr `{}` is also a Block.
    assert!(find_first(f, SyntaxKind::RecordExpr).is_none());
}

// -- Data-variant turbofish slot --------------------------------------

#[test]
fn variant_turbofish_all_three_shapes_parse() {
    // Bare turbofish, turbofish + positional, turbofish + named. Each of
    // the three variants carries exactly one turbofish and nothing else in
    // the tree does, so the variant count and the turbofish count coincide.
    let src = "mod M\ndata R {\n  A::<X>\n  B::<Y>(Int)\n  C::<Z> { f: Int }\n}\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    assert_eq!(count_kind(&out.tree, SyntaxKind::DataVariant), 3);
    assert_eq!(count_kind(&out.tree, SyntaxKind::Turbofish), 3);
}

// -- Round-trip -------------------------------------------------------

#[test]
fn with_and_empty_literal_trees_are_byte_complete() {
    for src in [
        "mod M\nfn f() {\n  p with { done: true }\n}\n",
        "mod M\nfn f() {\n  {}::<Admin> with u\n}\n",
        "mod M\nfn f() {\n  {}::<Admin>\n}\n",
        "mod M\ndata R {\n  A::<X>\n  B::<Y>(Int)\n  C::<Z> { f: Int }\n}\n",
    ] {
        let out = parse_str(src);
        assert_eq!(
            covered_bytes(&out.tree),
            src.len(),
            "byte-incomplete for {src:?}"
        );
        let rendered = ck_syntax::cst_to_source(&out.tree, src);
        assert_eq!(rendered, src, "round-trip failed for {src:?}");
    }
}

/// Count nodes of `kind` anywhere in the subtree under `node`.
fn count_kind(node: &SyntaxNode, kind: SyntaxKind) -> usize {
    let mut n = 0;
    for child in &node.children {
        if let ck_syntax::SyntaxChild::Node(child_node) = child {
            if child_node.kind == kind {
                n += 1;
            }
            n += count_kind(child_node, kind);
        }
    }
    n
}
