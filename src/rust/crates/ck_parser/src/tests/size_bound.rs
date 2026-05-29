//! `SizeBound` tests: the locked `( IntLit )` suffix on type references
//! from [types.md · Collections carry a maximum size](../../../../docs/types.md#collections-carry-a-maximum-size).
//!
//! Spelling: `List<Int>(12)`, `String(256)`, `Map<K, V>(N)`,
//! `Buffer<u8>(4096)`. The slot lives directly under a `TypeExpr`, after
//! the optional `GenericArgs`. The parser captures the shape on any type
//! reference; the rule that *every collection type carries a bound* (and
//! a non-collection cannot) is a type-system concern (E07xx), not the
//! parser's. These tests exercise the bound across every type position
//! the union fold reaches, plus recovery and round-trip.

use super::*;
use ck_lex::SyntaxKind;

/// Find the first `SizeBound` node reachable from `node`.
fn first_bound(node: &SyntaxNode) -> Option<&SyntaxNode> {
    find_first(node, SyntaxKind::SizeBound)
}

// -- Happy paths: each type position ----------------------------------

#[test]
fn return_type_with_generic_and_bound_parses() {
    let src = "mod M\nfn all() -> List<Int>(12) { x }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    assert!(first_bound(&out.tree).is_some(), "SizeBound under TypeExpr");
}

#[test]
fn return_type_without_generics_carries_bound() {
    // `String(256)` — the locked spelling for a bounded string type.
    let src = "mod M\nfn label() -> String(256) { x }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let ty = find_first(&out.tree, SyntaxKind::TypeExpr).expect("TypeExpr");
    assert!(find_first(ty, SyntaxKind::SizeBound).is_some());
    assert!(
        find_first(ty, SyntaxKind::GenericArgs).is_none(),
        "no GenericArgs on `String(256)`",
    );
}

#[test]
fn map_two_generic_args_then_bound_parses() {
    let src = "mod M\nfn t() -> Map<String, Int>(100) { x }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let ty = find_first(&out.tree, SyntaxKind::TypeExpr).expect("TypeExpr");
    assert!(find_first(ty, SyntaxKind::GenericArgs).is_some());
    assert!(find_first(ty, SyntaxKind::SizeBound).is_some());
}

#[test]
fn buffer_bound_in_param_position_parses() {
    let src = "mod M\nfn write(buf: Buffer<u8>(4096)) { x }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let param = find_first(&out.tree, SyntaxKind::Param).expect("Param");
    assert!(find_first(param, SyntaxKind::SizeBound).is_some());
}

#[test]
fn record_field_carries_bound() {
    let src = "mod M\nrecord Page { lines: List<String>(64) }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let field = find_first(&out.tree, SyntaxKind::RecordField).expect("RecordField");
    assert!(find_first(field, SyntaxKind::SizeBound).is_some());
}

#[test]
fn nested_bound_inside_generic_arg_parses() {
    // `List<Buffer<u8>(64)>(8)` — inner `Buffer<u8>(64)` is one generic
    // argument with its own bound; the outer `List<...>(8)` carries an
    // outer bound. Two `SizeBound` nodes must appear in the tree.
    let src = "mod M\nfn t() -> List<Buffer<u8>(64)>(8) { x }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let bounds: usize = count_kind(&out.tree, SyntaxKind::SizeBound);
    assert_eq!(bounds, 2, "expected an inner and an outer SizeBound");
}

#[test]
fn const_annotation_with_bound_parses() {
    let src = "mod M\nconst SLOTS: List<Int>(16) = xs;\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let decl = find_first(&out.tree, SyntaxKind::ConstDecl).expect("ConstDecl");
    assert!(find_first(decl, SyntaxKind::SizeBound).is_some());
}

#[test]
fn union_member_can_carry_bound_and_effect_stops_union_fold() {
    // `-> List<Int>(8) or ParseErr effect File` — the bound binds tighter
    // than `or`, then the union fold continues; the effect clause stops
    // the fold at `effect`.
    let src = "mod M\nfn read() -> List<Int>(8) or ParseErr effect File { x }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let union = find_first(&out.tree, SyntaxKind::UnionType).expect("UnionType");
    assert!(find_first(union, SyntaxKind::SizeBound).is_some());
    assert!(find_first(&out.tree, SyntaxKind::EffectClause).is_some());
}

#[test]
fn variant_positional_payload_carries_bound() {
    // `data Blob { Bytes(Buffer<u8>(4096)) }` — the variant payload is one
    // bounded type; the outer `)` closes the variant, the inner `)` closes
    // the bound.
    let src = "mod M\ndata Blob { Bytes(Buffer<u8>(4096)) }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let variant = find_first(&out.tree, SyntaxKind::VariantPositional).expect("VariantPositional");
    assert!(find_first(variant, SyntaxKind::SizeBound).is_some());
}

#[test]
fn catch_binder_with_bound_parses() {
    // `catch (e: Err(8))` — the inner `(8)` is the bound; the outer `)`
    // closes the catch binder. The two parens must not collide.
    let src = "mod M\nfn f() { catch (e: Err(8)) { log(e); } }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let pat = find_first(&out.tree, SyntaxKind::TypeAssertPattern).expect("TypeAssertPattern");
    assert!(find_first(pat, SyntaxKind::SizeBound).is_some());
}

// -- Single bare type stays bare (no SizeBound wrapper) ---------------

#[test]
fn type_without_bound_is_not_wrapped() {
    let src = "mod M\nfn f() -> Int { x }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    assert!(
        find_first(&out.tree, SyntaxKind::SizeBound).is_none(),
        "a bare type must not gain a SizeBound wrapper"
    );
}

// -- Recovery ---------------------------------------------------------

#[test]
fn non_literal_bound_emits_e0113() {
    let src = "mod M\nfn f() -> List<Int>(N) { x }\n";
    let out = parse_str(src);
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0113"), "codes={codes:?}");
    // The bound node is still present (recovery, not a hang).
    assert!(first_bound(&out.tree).is_some());
}

#[test]
fn empty_bound_emits_e0113() {
    let src = "mod M\nfn f() -> List<Int>() { x }\n";
    let out = parse_str(src);
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0113"), "codes={codes:?}");
    assert!(first_bound(&out.tree).is_some());
}

#[test]
fn missing_close_paren_emits_e0114() {
    let src = "mod M\nfn f() -> List<Int>(12 { x }\n";
    let out = parse_str(src);
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0114"), "codes={codes:?}");
}

// -- Byte-completeness / round-trip -----------------------------------

#[test]
fn size_bound_trees_are_byte_complete() {
    for src in [
        "mod M\nfn all() -> List<Int>(12) { x }\n",
        "mod M\nfn label() -> String(256) { x }\n",
        "mod M\nfn t() -> Map<String, Int>(100) { x }\n",
        "mod M\nfn write(buf: Buffer<u8>(4096)) { x }\n",
        "mod M\nrecord Page { lines: List<String>(64) }\n",
        "mod M\nfn t() -> List<Buffer<u8>(64)>(8) { x }\n",
        "mod M\nconst SLOTS: List<Int>(16) = xs;\n",
        "mod M\nfn read() -> List<Int>(8) or ParseErr effect File { x }\n",
        "mod M\ndata Blob { Bytes(Buffer<u8>(4096)) }\n",
        "mod M\nfn f() { catch (e: Err(8)) { log(e); } }\n",
        // recovery shapes must round-trip too (lossless-CST contract).
        "mod M\nfn f() -> List<Int>(N) { x }\n",
        "mod M\nfn f() -> List<Int>() { x }\n",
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

/// Count `kind` nodes anywhere in the subtree under `node`.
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
