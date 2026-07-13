//! Tests for the type-declaration slice (2026-05-29): the `type` and
//! `newtype` keywords, named lowercase generic parameters
//! (`<size: Size>`), `composes` on traits with generic args, the `where`
//! clause on functions, and type-level value / wildcard generic arguments
//! (`String<12>`, `Role<"Admin">`, `Sized<_, _>`). Grammar locked in
//! `docs/types.md` · "Five type-declaration keywords" and
//! `docs/traits.md` · "Named lowercase parameters".

use super::*;
use ck_lex::SyntaxKind;

// -- scalar-leaf `newtype` (slice 1/2, `Floor.ck`) --------------------

#[test]
fn newtype_leaf_attr_block_parses() {
    let out = parse_str("mod M\nnewtype i8 { size: 8, signed: true, float: false }\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let nt = find_first(&out.tree, SyntaxKind::NewtypeDecl).expect("NewtypeDecl");
    let attrs = find_first(nt, SyntaxKind::LeafAttrs).expect("LeafAttrs");
    let n_attr = attrs
        .children
        .iter()
        .filter(|c| matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::LeafAttr))
        .count();
    assert_eq!(n_attr, 3);
}

#[test]
fn newtype_alias_form_parses() {
    // `newtype Handle = usize` — an alias leaf (distinct identity, same word).
    let out = parse_str("mod M\nnewtype Handle = usize\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let nt = find_first(&out.tree, SyntaxKind::NewtypeDecl).expect("NewtypeDecl");
    assert!(find_first(nt, SyntaxKind::TypeExpr).is_some());
}

#[test]
fn where_clause_enumerated_or_list_parses() {
    // `where T is i8 or i16 or u8` — the enumerated bound folds into a union.
    let out = parse_str(
        "mod M\nfn iadd<T>(a: T, b: T) -> T where T is i8 or i16 or u8 = intrinsic.iadd(a, b)\n",
    );
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let wc = find_first(&out.tree, SyntaxKind::WhereClause).expect("WhereClause");
    assert!(find_first(wc, SyntaxKind::UnionType).is_some());
}

#[test]
fn where_clause_and_separated_predicates_parse() {
    // `where From is … and To is …` — `and` separates predicates.
    let out = parse_str(
        "mod M\nfn conv<From, To>(x: From) -> To where From is i8 or i16 and To is u8 or u16 = intrinsic.ireduce(x)\n",
    );
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
}

#[test]
fn intrinsic_opcode_body_parses() {
    let out = parse_str("mod M\nfn iadd(a: i64, b: i64) -> i64 = intrinsic.iadd(a, b)\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let body = find_first(&out.tree, SyntaxKind::IntrinsicBody).expect("IntrinsicBody");
    assert!(find_first(body, SyntaxKind::ArgList).is_some());
}

// -- `type` aliases ---------------------------------------------------

#[test]
fn type_alias_over_primitive_parses() {
    let out = parse_str("mod M\ntype Id = u64\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    assert!(find_first(&out.tree, SyntaxKind::TypeAliasDecl).is_some());
}

#[test]
fn type_alias_with_numeric_generic_arg_parses() {
    // `String<12>` — an integer literal in a generic-argument slot.
    let out = parse_str("mod M\ntype Name = String<12>\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let alias = find_first(&out.tree, SyntaxKind::TypeAliasDecl).expect("TypeAliasDecl");
    assert!(find_first(alias, SyntaxKind::GenericArgs).is_some());
}

#[test]
fn type_alias_nested_numeric_generic_args_parse() {
    let out = parse_str("mod M\ntype Addresses = List<String<256>, 8>\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
}

#[test]
fn type_alias_with_generic_params_and_union_rhs_parses() {
    // `type Result<T> = T or Error` — binder list on the alias name plus a
    // union right-hand side via the shared type-expression production.
    let out = parse_str("mod M\ntype Result<T> = T or Error\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let alias = find_first(&out.tree, SyntaxKind::TypeAliasDecl).expect("TypeAliasDecl");
    assert!(find_first(alias, SyntaxKind::GenericParams).is_some());
    assert!(find_first(alias, SyntaxKind::UnionType).is_some());
}

#[test]
fn type_alias_missing_name_emits_e0115() {
    let out = parse_str("mod M\ntype = u64\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0115"), "codes={codes:?}");
}

#[test]
fn type_alias_missing_eq_emits_e0116() {
    let out = parse_str("mod M\ntype Id u64\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0116"), "codes={codes:?}");
}

// -- `newtype` --------------------------------------------------------

#[test]
fn newtype_named_param_no_body_parses() {
    // `newtype Role<tag: Name>` — a lowercase named parameter, no body.
    let out = parse_str("mod M\nnewtype Role<tag: Name>\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let nt = find_first(&out.tree, SyntaxKind::NewtypeDecl).expect("NewtypeDecl");
    assert!(find_first(nt, SyntaxKind::GenericParams).is_some());
}

#[test]
fn newtype_composes_with_generic_args_parses() {
    let src = "mod M\nnewtype List<T, size: Size> composes Collection<T, size>, Eq, Ord, Show\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let nt = find_first(&out.tree, SyntaxKind::NewtypeDecl).expect("NewtypeDecl");
    let composes = find_first(nt, SyntaxKind::ComposesClause).expect("ComposesClause");
    // The composed `Collection<T, size>` carries a GenericArgs child.
    assert!(find_first(composes, SyntaxKind::GenericArgs).is_some());
}

#[test]
fn newtype_missing_name_emits_e0117() {
    let out = parse_str("mod M\nnewtype = u64\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0117"), "codes={codes:?}");
}

#[test]
fn newtype_rep_then_composes_parses() {
    // The authored root-`Types.ck` form (values V3c): a named-tuple rep
    // followed by a `composes` clause. Previously the trailing `composes`
    // fell out of the declaration and died as top-level E0013.
    let src = "mod M\nnewtype Str<size: Size> = (| position: usize, len: usize |) composes Sized<Str, size>, Equals\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let nt = find_first(&out.tree, SyntaxKind::NewtypeDecl).expect("NewtypeDecl");
    assert!(find_first(nt, SyntaxKind::TupleType).is_some());
    assert!(find_first(nt, SyntaxKind::ComposesClause).is_some());

    // The typed accessors read the same shape: a fully-labeled tuple target
    // is the NAMED-TUPLE rep (§2a — named, sealed; never `Tuple<…>`), and the
    // composes clause yields its trait head names in source order.
    let Some(ck_syntax::DeclHead::Newtype(decl)) = ck_syntax::DeclHead::from_node(nt) else {
        panic!("NewtypeDecl head");
    };
    let rep = decl.rep().expect("named-tuple rep");
    let components = rep.tuple_labeled_components();
    let labels: Vec<_> = components
        .iter()
        .map(|(label, _)| label.expect("labeled").text(src))
        .collect();
    assert_eq!(labels, ["position", "len"]);
    let composed: Vec<_> = decl.composed_traits().map(|t| t.text(src)).collect();
    assert_eq!(composed, ["Sized", "Equals"]);
}

#[test]
fn newtype_positional_tuple_target_is_not_a_rep() {
    // A positional tuple target stays a plain alias target — only the
    // fully-labeled spelling is the named-tuple rep.
    let out = parse_str("mod M\nnewtype P = (| u8, u8 |)\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let nt = find_first(&out.tree, SyntaxKind::NewtypeDecl).expect("NewtypeDecl");
    let Some(ck_syntax::DeclHead::Newtype(decl)) = ck_syntax::DeclHead::from_node(nt) else {
        panic!("NewtypeDecl head");
    };
    assert!(decl.rep().is_none());
    assert!(decl.alias_target().is_some());
}

// -- Named lowercase parameter annotation -----------------------------

#[test]
fn record_named_param_annotation_parses() {
    // The `: Size` annotation on `size` is captured as a TypeExpr sibling
    // under GenericParams; the binder Idents stay direct children.
    let out = parse_str("mod M\nrecord Tape<T, size: Size> { cursor: usize }\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let params = find_first(&out.tree, SyntaxKind::GenericParams).expect("GenericParams");
    assert!(
        find_first(params, SyntaxKind::TypeExpr).is_some(),
        "the `: Size` annotation parses as a TypeExpr",
    );
}

// -- Record-field `= default` value -----------------------------------

#[test]
fn record_field_default_value_parses() {
    // `label: String = "none"` — the `= Expr` default lives as the field's
    // expression child (read by `RecordField::value()`), TY6 fills it.
    let out = parse_str("mod M\nrecord Q { id: u64, label: String = \"none\", tag: String }\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    // A mixed record (defaulted field between two required ones) parses
    // cleanly; the `"none"` default is captured as a Literal somewhere in the
    // record body.
    let rec = find_first(&out.tree, SyntaxKind::RecordDecl).expect("RecordDecl");
    assert!(
        find_first(rec, SyntaxKind::Literal).is_some(),
        "the `\"none\"` default parses as a Literal in the record body",
    );
}

#[test]
fn record_field_default_numeric_parses() {
    let out = parse_str("mod M\nrecord Counter { count: Int = 0 }\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let field = find_first(&out.tree, SyntaxKind::RecordField).expect("RecordField");
    assert!(
        find_first(field, SyntaxKind::Literal).is_some(),
        "the `= 0` default parses as a Literal child of the field",
    );
}

#[test]
fn record_field_missing_default_rhs_emits_e0048() {
    // `= ` with no expression after it surfaces the slice-10 missing-RHS code.
    let out = parse_str("mod M\nrecord Q { label: String = }\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0048"), "codes={codes:?}");
}

// -- `composes` on a trait --------------------------------------------

#[test]
fn trait_composes_trait_with_generic_args_parses() {
    let src = "mod M\ntrait Collection<T, size: Size> composes Sized<T, size> {\n  fn len(c: T) -> usize\n}\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let tr = find_first(&out.tree, SyntaxKind::TraitDecl).expect("TraitDecl");
    assert!(find_first(tr, SyntaxKind::ComposesClause).is_some());
    assert!(find_first(tr, SyntaxKind::TraitMethod).is_some());
}

// -- `where` clause ---------------------------------------------------

#[test]
fn fn_where_clause_with_wildcard_args_parses() {
    let src = "mod M\nfn capacity<T>(c: T) -> Size where T is Sized<_, _> {\n  c.size\n}\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let f = find_first(&out.tree, SyntaxKind::FnDecl).expect("FnDecl");
    assert!(find_first(f, SyntaxKind::WhereClause).is_some());
    // The body still parses after the where clause.
    assert!(find_first(f, SyntaxKind::Block).is_some());
}

#[test]
fn where_clause_missing_is_emits_e0118() {
    let out = parse_str("mod M\nfn f<T>(c: T) -> T where T Sized<_, _> {\n  c\n}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0118"), "codes={codes:?}");
}

// -- Top-level dispatch + round-trip ----------------------------------

#[test]
fn type_and_newtype_are_top_level_keywords() {
    // Neither emits E0013 (unexpected top-level token); both lex as
    // keywords now, not Idents.
    let out = parse_str("mod M\ntype Id = u64\nnewtype Role<tag: Name>\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(out.diagnostics.is_empty(), "codes={codes:?}");
}

#[test]
fn type_decl_trees_are_byte_complete() {
    for src in [
        "mod M\ntype Id = u64\n",
        "mod M\ntype Name = String<12>\n",
        "mod M\ntype Addresses = List<String<256>, 8>\n",
        "mod M\ntype Result<T> = T or Error\n",
        "mod M\nnewtype Role<tag: Name>\n",
        "mod M\nnewtype List<T, size: Size> composes Collection<T, size>, Eq\n",
        "mod M\ntype Admin = Role<\"Admin\">\n",
        "mod M\nfn capacity<T>(c: T) -> Size where T is Sized<_, _> {\n  c.size\n}\n",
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
