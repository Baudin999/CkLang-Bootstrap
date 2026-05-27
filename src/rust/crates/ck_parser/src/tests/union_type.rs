//! `UnionType` tests: `or`-unions in type position
//! (`Task or TaskErr`, `String or EmptyString`, `Error or NoCause`).
//!
//! `or` is the only boolean keyword that produces a type
//! (docs/syntax.md: *"In type position, only `or` produces a type (a
//! union); `and` is constraint-only"*). A single type stays a bare
//! `TypeExpr`; only a genuine union wraps its members in a `UnionType`,
//! so the slice-5 CST shape is unchanged for the common case. These
//! tests exercise every type position the union fold reaches — return
//! types, params, fields, generic args, `const` annotations, and the
//! `catch`/`for` type-assert binder — plus recovery and round-trip.

use super::*;
use ck_lex::SyntaxKind;

/// Count direct `TypeExpr` children of a node (union members are direct
/// children of `UnionType`).
fn member_count(node: &SyntaxNode) -> usize {
    node.children
        .iter()
        .filter(|c| matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::TypeExpr))
        .count()
}

// -- Happy paths: each type position ----------------------------------

#[test]
fn union_return_type_parses() {
    // The canonical error shape from docs/errors.md and the corpus:
    // `-> Task or TaskErr`.
    let src = "mod M\nfn complete(id: i64) -> Task or TaskErr { x }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let union = find_first(&out.tree, SyntaxKind::UnionType).expect("UnionType");
    assert_eq!(member_count(union), 2);
}

#[test]
fn three_member_union_parses() {
    let src = "mod M\nfn f() -> A or B or C { x }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let union = find_first(&out.tree, SyntaxKind::UnionType).expect("UnionType");
    assert_eq!(member_count(union), 3);
}

#[test]
fn union_return_type_then_effect_clause_stops_at_effect() {
    // `-> Unit or FileErr effect File` — the union fold must stop at the
    // `effect` keyword, leaving the EffectClause to its own production.
    let src = "mod M\nfn save() -> Unit or FileErr effect File { x }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let union = find_first(&out.tree, SyntaxKind::UnionType).expect("UnionType");
    assert_eq!(member_count(union), 2);
    assert!(
        find_first(&out.tree, SyntaxKind::EffectClause).is_some(),
        "effect clause should parse after the union return type"
    );
}

#[test]
fn union_param_type_parses() {
    let src = "mod M\nfn greet(name: String or EmptyString) { x }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let param = find_first(&out.tree, SyntaxKind::Param).expect("Param");
    let union = find_first(param, SyntaxKind::UnionType).expect("UnionType in param");
    assert_eq!(member_count(union), 2);
}

#[test]
fn union_record_field_type_parses() {
    let src = "mod M\nrecord Person { middle: String or EmptyString }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let field = find_first(&out.tree, SyntaxKind::RecordField).expect("RecordField");
    let union = find_first(field, SyntaxKind::UnionType).expect("UnionType in field");
    assert_eq!(member_count(union), 2);
}

#[test]
fn union_inside_generic_arg_parses() {
    // `List<Task or TaskErr>` — the union is one generic argument; the
    // arg-list separator logic still closes on `>`.
    let src = "mod M\nfn f() -> List<Task or TaskErr> { x }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let args = find_first(&out.tree, SyntaxKind::GenericArgs).expect("GenericArgs");
    let union = find_first(args, SyntaxKind::UnionType).expect("UnionType in generic arg");
    assert_eq!(member_count(union), 2);
}

#[test]
fn union_const_annotation_parses() {
    let src = "mod M\nconst SENTINEL: Error or NoCause = e;\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let decl = find_first(&out.tree, SyntaxKind::ConstDecl).expect("ConstDecl");
    let union = find_first(decl, SyntaxKind::UnionType).expect("UnionType in const");
    assert_eq!(member_count(union), 2);
}

#[test]
fn union_in_catch_binder_parses() {
    // `catch(e: HttpErr::NotFound or NetErr)` — the type-assert pattern
    // folds the union after the `:` separator. A namespaced variant is a
    // valid union member (its `::` path is parsed by `parse_type_path`).
    let src = "mod M\nfn f() { catch (e: HttpErr::NotFound or NetErr) { log(e); } }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let pat = find_first(&out.tree, SyntaxKind::TypeAssertPattern).expect("TypeAssertPattern");
    let union = find_first(pat, SyntaxKind::UnionType).expect("UnionType in catch binder");
    assert_eq!(member_count(union), 2);
}

// -- Single type stays bare (no UnionType wrapper) --------------------

#[test]
fn single_type_is_not_wrapped_in_union() {
    let src = "mod M\nfn f() -> Task { x }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    assert!(
        find_first(&out.tree, SyntaxKind::UnionType).is_none(),
        "a single type must not gain a UnionType wrapper"
    );
    // The bare TypeExpr is still present, directly under ReturnType.
    assert!(find_first(&out.tree, SyntaxKind::TypeExpr).is_some());
}

// -- Recovery ---------------------------------------------------------

#[test]
fn union_with_missing_trailing_member_emits_e0019() {
    // `-> Task or {` — the `or` is consumed, then the member parse finds
    // `{` (not a type head) and reuses E0019. The fn body still opens.
    let src = "mod M\nfn f() -> Task or { x }\n";
    let out = parse_str(src);
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0019"), "codes={codes:?}");
    // The leading `or` was consumed, so a UnionType node is still built
    // (one good member + one errored member) — recovery, not a hang.
    assert!(find_first(&out.tree, SyntaxKind::UnionType).is_some());
}

// -- Byte-completeness ------------------------------------------------

#[test]
fn union_trees_are_byte_complete() {
    for src in [
        "mod M\nfn complete(id: i64) -> Task or TaskErr { x }\n",
        "mod M\nfn f() -> A or B or C { x }\n",
        "mod M\nfn save() -> Unit or FileErr effect File { x }\n",
        "mod M\nfn greet(name: String or EmptyString) { x }\n",
        "mod M\nrecord Person { middle: String or EmptyString }\n",
        "mod M\nfn f() -> List<Task or TaskErr> { x }\n",
        "mod M\nconst SENTINEL: Error or NoCause = e;\n",
        "mod M\nfn f() { catch (e: HttpErr::NotFound or NetErr) { log(e); } }\n",
        // recovery shape must round-trip too (lossless-CST contract).
        "mod M\nfn f() -> Task or { x }\n",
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
