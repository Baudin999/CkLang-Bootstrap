//! Tests for the structural `Tuple` grammar (Stage G): the `(| … |)` type in
//! type position, the `(| … |)` literal in expr position (positional and
//! labeled), and positional component access (`t.0`). The token pair `(|` / `|)`
//! is locked (owner 2026-07-07).

use super::*;
use crate::expr::parse_expression;
use ck_lex::{SyntaxKind, lex};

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

// -- Tuple TYPE (type position) ----------------------------------------------

#[test]
fn positional_tuple_type_parses() {
    let out = parse_str("mod M\nfn f(t: (| Int, String, Bool |)) {}\n");
    assert!(out.diagnostics.is_empty(), "diags: {:?}", out.diagnostics);
    let ty = find_first(&out.tree, SyntaxKind::TupleType).expect("TupleType");
    let components = ck_syntax::TypeRef::from_node(ty).expect("TypeRef");
    assert!(components.is_tuple());
    assert_eq!(components.tuple_components().count(), 3);
}

#[test]
fn labeled_tuple_type_parses() {
    // The `String` rep and Alloc's `alloc` return use labeled components.
    let out = parse_str("mod M\nfn f() -> (| position: usize, len: usize |) {}\n");
    assert!(out.diagnostics.is_empty(), "diags: {:?}", out.diagnostics);
    let ty = find_first(&out.tree, SyntaxKind::TupleType).expect("TupleType");
    // Labels are `Ident` tokens; the component types are the two `TypeExpr`s.
    assert_eq!(
        ck_syntax::TypeRef::from_node(ty)
            .expect("TypeRef")
            .tuple_components()
            .count(),
        2
    );
}

#[test]
fn tuple_type_as_newtype_alias_target_parses() {
    // `newtype String<size: Size> = (| position: usize, len: usize |)` (Types.ck):
    // the tuple type is the alias target of a `newtype`.
    let out = parse_str("mod M\nnewtype Geo = (| lat: f64, lon: f64 |)\n");
    assert!(out.diagnostics.is_empty(), "diags: {:?}", out.diagnostics);
    assert!(find_first(&out.tree, SyntaxKind::TupleType).is_some());
}

#[test]
fn unterminated_tuple_type_emits_e0130() {
    let out = parse_str("mod M\nfn f(t: (| Int, Int) {}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0130"), "codes={codes:?}");
}

// -- Tuple LITERAL (expr position) -------------------------------------------

#[test]
fn positional_tuple_literal_parses() {
    let out = parse_expr_str("(| 1, \"hi\", true |)");
    assert!(out.diagnostics.is_empty(), "diags: {:?}", out.diagnostics);
    let expr = first_expr_child(&out);
    assert_eq!(expr.kind, SyntaxKind::TupleExpr);
    let tuple = ck_syntax::TupleExpr::from_node(expr).expect("TupleExpr");
    assert_eq!(tuple.components().count(), 3);
}

#[test]
fn labeled_tuple_literal_parses() {
    // Alloc's `alloc` body: `(| handle: …, arena: … |)`.
    let out = parse_expr_str("(| handle: h, arena: a |)");
    assert!(out.diagnostics.is_empty(), "diags: {:?}", out.diagnostics);
    let expr = first_expr_child(&out);
    assert_eq!(expr.kind, SyntaxKind::TupleExpr);
    // Labels are tokens; the two component values are the child expr nodes.
    assert_eq!(
        ck_syntax::TupleExpr::from_node(expr)
            .expect("TupleExpr")
            .components()
            .count(),
        2
    );
}

#[test]
fn tuple_literal_composes_with_pratt_operators() {
    // A distinct head token, so a tuple literal slots into a call argument.
    let out = parse_expr_str("f((| 1, 2 |))");
    assert!(out.diagnostics.is_empty(), "diags: {:?}", out.diagnostics);
    assert!(find_first(&out.tree, SyntaxKind::TupleExpr).is_some());
}

#[test]
fn unterminated_tuple_literal_emits_e0131() {
    let out = parse_expr_str("(| 1, 2");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0131"), "codes={codes:?}");
}

// -- Component access ---------------------------------------------------------

#[test]
fn positional_component_access_parses() {
    // `t.0` — a positional tuple index; the selector is an `IntLit`, exposed by
    // `MemberExpr::component_index` (named access uses `field_name`).
    let out = parse_expr_str("t.0");
    assert!(out.diagnostics.is_empty(), "diags: {:?}", out.diagnostics);
    let member = find_first(&out.tree, SyntaxKind::MemberExpr).expect("MemberExpr");
    let m = ck_syntax::MemberExpr::from_node(member).expect("MemberExpr view");
    assert!(m.component_index().is_some(), "expected an IntLit index");
    assert!(m.field_name().is_none(), "positional access has no Ident");
}

#[test]
fn named_component_access_still_parses() {
    // Labeled access `t.name` stays an `Ident`-selector `MemberExpr` — the new
    // `IntLit` branch does not disturb the existing field-access form.
    let out = parse_expr_str("t.name");
    assert!(out.diagnostics.is_empty(), "diags: {:?}", out.diagnostics);
    let member = find_first(&out.tree, SyntaxKind::MemberExpr).expect("MemberExpr");
    let m = ck_syntax::MemberExpr::from_node(member).expect("MemberExpr view");
    assert!(m.field_name().is_some());
    assert!(m.component_index().is_none());
}
