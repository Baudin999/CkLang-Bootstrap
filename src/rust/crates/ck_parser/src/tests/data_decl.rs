//! `DataDecl` production tests (slice 6).

use super::*;
use ck_lex::SyntaxKind;

#[test]
fn data_bare_variants_parse_cleanly() {
    let out = parse_str("mod M\ndata Color { Red, Green, Blue }\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let data = find_first(&out.tree, SyntaxKind::DataDecl).expect("DataDecl");
    let variants: Vec<_> = data
        .children
        .iter()
        .filter_map(|c| match c {
            ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::DataVariant => Some(n),
            _ => None,
        })
        .collect();
    assert_eq!(variants.len(), 3);
    // Bare variants have no payload nodes.
    for v in &variants {
        assert!(find_first(v, SyntaxKind::VariantPositional).is_none());
        assert!(find_first(v, SyntaxKind::VariantNamed).is_none());
    }
}

#[test]
fn data_positional_variant_parses() {
    let out = parse_str("mod M\ndata Option<T> { None, Some(T) }\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let data = find_first(&out.tree, SyntaxKind::DataDecl).expect("DataDecl");
    assert!(find_first(data, SyntaxKind::GenericParams).is_some());
    let positional = find_first(data, SyntaxKind::VariantPositional).expect("VariantPositional");
    // The payload contains exactly one TypeExpr (the `T`).
    let type_exprs: usize = positional
        .children
        .iter()
        .filter(|c| matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::TypeExpr))
        .count();
    assert_eq!(type_exprs, 1);
}

#[test]
fn data_named_variant_parses() {
    let out =
        parse_str("mod M\ndata Proto { Malformed, Auth { reason: String, attempts: Int } }\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let data = find_first(&out.tree, SyntaxKind::DataDecl).expect("DataDecl");
    let named = find_first(data, SyntaxKind::VariantNamed).expect("VariantNamed");
    let fields: usize = named
        .children
        .iter()
        .filter(
            |c| matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::RecordField),
        )
        .count();
    assert_eq!(fields, 2);
}

#[test]
fn data_mixed_variant_shapes_in_one_body() {
    let src = "mod M\ndata Proto {\n  Malformed,\n  Invalid(List<String>),\n  Auth { reason: String },\n}\n";
    let out = parse_str(src);
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let data = find_first(&out.tree, SyntaxKind::DataDecl).expect("DataDecl");
    let variants: Vec<_> = data
        .children
        .iter()
        .filter_map(|c| match c {
            ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::DataVariant => Some(n),
            _ => None,
        })
        .collect();
    assert_eq!(variants.len(), 3);
    // First bare, second positional, third named.
    assert!(find_first(variants[0], SyntaxKind::VariantPositional).is_none());
    assert!(find_first(variants[0], SyntaxKind::VariantNamed).is_none());
    assert!(find_first(variants[1], SyntaxKind::VariantPositional).is_some());
    assert!(find_first(variants[2], SyntaxKind::VariantNamed).is_some());
}

#[test]
fn data_missing_name_emits_e0023() {
    let out = parse_str("mod M\ndata { Red }\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0023"), "codes={codes:?}");
}

#[test]
fn data_missing_open_brace_emits_e0024() {
    // Second decl must still parse — the recovery contract.
    let out = parse_str("mod M\ndata Color\ndata Other { A }\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0024"), "codes={codes:?}");
    let datas: Vec<_> = out
        .tree
        .children
        .iter()
        .filter_map(|c| match c {
            ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::DataDecl => Some(n),
            _ => None,
        })
        .collect();
    assert_eq!(datas.len(), 2);
}

#[test]
fn data_unterminated_body_emits_e0025() {
    let out = parse_str("mod M\ndata Color { Red, Green\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0025"), "codes={codes:?}");
}

#[test]
fn data_stray_token_in_body_emits_e0026() {
    let out = parse_str("mod M\ndata Color { 42, Red }\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0026"), "codes={codes:?}");
    // Recovery: the trailing `Red` variant still surfaces.
    let data = find_first(&out.tree, SyntaxKind::DataDecl).expect("DataDecl");
    let variants: usize = data
        .children
        .iter()
        .filter(
            |c| matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::DataVariant),
        )
        .count();
    assert!(
        variants >= 1,
        "expected at least one DataVariant after recovery"
    );
}

#[test]
fn data_positional_missing_close_paren_emits_e0027() {
    let out = parse_str("mod M\ndata Option<T> { Some(T }\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0027"), "codes={codes:?}");
}

#[test]
fn data_tree_is_byte_complete() {
    let src = "mod M\ndata Proto {\n  Malformed,\n  Invalid(List<String>),\n  Auth { reason: String, attempts: Int },\n}\n";
    let out = parse_str(src);
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let covered = covered_bytes(&out.tree);
    assert_eq!(covered, src.len());
}
