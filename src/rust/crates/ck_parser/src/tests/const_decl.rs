//! `ConstDecl` production tests (slice 25).

use super::*;
use ck_lex::SyntaxKind;

#[test]
fn const_simple_parses_cleanly() {
    let out = parse_str("mod M\nconst MAX: Int = 1024;\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let c = find_first(&out.tree, SyntaxKind::ConstDecl).expect("ConstDecl");
    // The annotation is a TypeExpr; the value is a slice-10 expression.
    assert!(find_first(c, SyntaxKind::TypeExpr).is_some());
    assert!(find_first(c, SyntaxKind::Literal).is_some());
}

#[test]
fn const_value_is_full_expression() {
    // The value slot is the slice-10 Pratt parser, so arithmetic and
    // calls parse without any const-specific expression grammar.
    let out = parse_str("mod M\nconst LIMIT: Int = 4 * 1024 + len(xs);\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let c = find_first(&out.tree, SyntaxKind::ConstDecl).expect("ConstDecl");
    assert!(find_first(c, SyntaxKind::BinaryExpr).is_some());
    assert!(find_first(c, SyntaxKind::CallExpr).is_some());
}

#[test]
fn const_with_generic_type_parses() {
    let out = parse_str("mod M\nconst SEEDS: List<Int> = [1, 2, 3];\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let c = find_first(&out.tree, SyntaxKind::ConstDecl).expect("ConstDecl");
    let ty = find_first(c, SyntaxKind::TypeExpr).expect("TypeExpr");
    assert!(find_first(ty, SyntaxKind::GenericArgs).is_some());
    assert!(find_first(c, SyntaxKind::ListExpr).is_some());
}

#[test]
fn const_missing_name_emits_e0083() {
    let out = parse_str("mod M\nconst : Int = 1;\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0083"), "codes={codes:?}");
}

#[test]
fn const_missing_colon_emits_e0084() {
    let out = parse_str("mod M\nconst MAX Int = 1;\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0084"), "codes={codes:?}");
}

#[test]
fn const_missing_eq_emits_e0085() {
    let out = parse_str("mod M\nconst MAX: Int 1;\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0085"), "codes={codes:?}");
}

#[test]
fn const_missing_semicolon_emits_e0086() {
    // Recovery: the trailing record decl must still parse.
    let out = parse_str("mod M\nconst MAX: Int = 1\nrecord R { x: Int }\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0086"), "codes={codes:?}");
    assert!(find_first(&out.tree, SyntaxKind::RecordDecl).is_some());
}

#[test]
fn const_missing_value_emits_e0048() {
    // A missing RHS reuses the slice-10 "expected expression" code rather
    // than a const-specific one — the value slot is an ordinary expression.
    let out = parse_str("mod M\nconst MAX: Int = ;\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0048"), "codes={codes:?}");
}

#[test]
fn const_recovers_to_next_decl() {
    // A malformed const must not swallow the following declaration.
    let out = parse_str("mod M\nconst = bad;\nfn next() {}\n");
    assert!(find_first(&out.tree, SyntaxKind::FnDecl).is_some());
}

#[test]
fn const_tree_is_byte_complete() {
    let src = "mod M\nconst LIMIT: Int = 4 * 1024;\n";
    let out = parse_str(src);
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    assert_eq!(covered_bytes(&out.tree), src.len());
}
