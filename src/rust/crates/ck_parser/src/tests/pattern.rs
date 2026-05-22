//! Slice-13 pattern-production tests.
//!
//! Patterns are exercised through real `let` bindings — slice 13's only
//! production caller. Match arms (slice 14) and catch binders (slice 15)
//! will add more callers; until then, every pattern shape we test rides
//! on top of `parse_let_stmt`. Block-level shapes (trailing expression
//! handling, `;` recovery) remain covered by `tests/stmt.rs` and
//! `tests/block.rs`.

use super::*;
use ck_lex::SyntaxKind;

fn first_let(out: &ParseOutput) -> &SyntaxNode {
    find_first(&out.tree, SyntaxKind::LetStmt).expect("LetStmt")
}

fn codes(out: &ParseOutput) -> Vec<&'static str> {
    out.diagnostics.iter().map(|d| d.code).collect()
}

// -- Primary forms ----------------------------------------------------

#[test]
fn ident_pattern_parses_for_bare_identifier() {
    let out = parse_str("mod M\nfn f() { let x = 1; }\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let lets = first_let(&out);
    assert!(find_first(lets, SyntaxKind::IdentPattern).is_some());
}

#[test]
fn wildcard_pattern_parses() {
    let out = parse_str("mod M\nfn f() { let _ = 1; }\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let lets = first_let(&out);
    assert!(find_first(lets, SyntaxKind::WildcardPattern).is_some());
}

#[test]
fn literal_patterns_each_wrap_in_literal_pattern_node() {
    // A literal in pattern position rarely matters for `let` (an
    // irrefutable literal pattern is a runtime check by another name),
    // but the parser still accepts it — refutability is a resolver
    // concern, not a parser concern.
    for src in [
        "mod M\nfn f() { let 42 = x; }\n",
        "mod M\nfn f() { let 3.14 = x; }\n",
        "mod M\nfn f() { let \"hi\" = x; }\n",
        "mod M\nfn f() { let 'c' = x; }\n",
        "mod M\nfn f() { let true = x; }\n",
        "mod M\nfn f() { let false = x; }\n",
    ] {
        let out = parse_str(src);
        assert!(
            out.diagnostics.is_empty(),
            "src={src:?} diags={:?}",
            out.diagnostics
        );
        let lets = first_let(&out);
        assert!(
            find_first(lets, SyntaxKind::LiteralPattern).is_some(),
            "src={src:?}"
        );
    }
}

// -- ConsPattern ------------------------------------------------------

#[test]
fn cons_pattern_with_positional_payload_parses() {
    let out = parse_str("mod M\nfn f() { let Some(x) = y; }\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let lets = first_let(&out);
    let cons = find_first(lets, SyntaxKind::ConsPattern).expect("ConsPattern");
    assert!(find_first(cons, SyntaxKind::PathExpr).is_some());
    assert!(find_first(cons, SyntaxKind::PatternArgList).is_some());
}

#[test]
fn cons_pattern_with_named_payload_parses() {
    let out = parse_str("mod M\nfn f() { let Point { x, y } = p; }\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let lets = first_let(&out);
    let cons = find_first(lets, SyntaxKind::ConsPattern).expect("ConsPattern");
    assert!(find_first(cons, SyntaxKind::FieldPatternList).is_some());
    // Pun shorthand: `{ x, y }` → two FieldPatterns, each Ident-only.
    let field_list = find_first(cons, SyntaxKind::FieldPatternList).expect("FieldPatternList");
    let fields: usize = field_list
        .children
        .iter()
        .filter(
            |c| matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::FieldPattern),
        )
        .count();
    assert_eq!(fields, 2);
}

#[test]
fn cons_pattern_with_explicit_field_bindings_parses() {
    let out = parse_str("mod M\nfn f() { let Point { x: a, y: b } = p; }\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let lets = first_let(&out);
    let cons = find_first(lets, SyntaxKind::ConsPattern).expect("ConsPattern");
    let field_list = find_first(cons, SyntaxKind::FieldPatternList).expect("FieldPatternList");
    // Each field carries its own IdentPattern under FieldPattern — the
    // value-pattern after `:` is a fresh parse_pattern call.
    let with_inner: usize = field_list
        .children
        .iter()
        .filter_map(|c| match c {
            ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::FieldPattern => {
                find_first(n, SyntaxKind::IdentPattern).map(|_| n)
            }
            _ => None,
        })
        .count();
    assert_eq!(with_inner, 2);
}

#[test]
fn cons_pattern_path_only_multi_segment_parses() {
    let out = parse_str("mod M\nfn f() { let FileErr::NotFound = e; }\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let lets = first_let(&out);
    let cons = find_first(lets, SyntaxKind::ConsPattern).expect("ConsPattern");
    let path = find_first(cons, SyntaxKind::PathExpr).expect("PathExpr");
    let idents: usize = path
        .children
        .iter()
        .filter(|c| matches!(c, ck_syntax::SyntaxChild::Token(t) if t.kind == SyntaxKind::Ident))
        .count();
    assert_eq!(idents, 2);
}

#[test]
fn rest_pattern_in_field_list_parses() {
    let out = parse_str("mod M\nfn f() { let User { name, .. } = u; }\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let lets = first_let(&out);
    let field_list = find_first(lets, SyntaxKind::FieldPatternList).expect("FieldPatternList");
    assert!(find_first(field_list, SyntaxKind::RestPattern).is_some());
}

#[test]
fn nested_pattern_inside_cons_payload_parses() {
    let out = parse_str("mod M\nfn f() { let Some(Point { x, y }) = z; }\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let lets = first_let(&out);
    let outer = find_first(lets, SyntaxKind::ConsPattern).expect("outer ConsPattern");
    let arg_list = find_first(outer, SyntaxKind::PatternArgList).expect("PatternArgList");
    // The inner Point { x, y } is itself a ConsPattern nested in args.
    assert!(find_first(arg_list, SyntaxKind::ConsPattern).is_some());
}

// -- ListPattern ------------------------------------------------------

#[test]
fn list_pattern_empty_parses() {
    let out = parse_str("mod M\nfn f() { let [] = xs; }\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let lets = first_let(&out);
    assert!(find_first(lets, SyntaxKind::ListPattern).is_some());
}

#[test]
fn list_pattern_singleton_parses() {
    let out = parse_str("mod M\nfn f() { let [x] = xs; }\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let lets = first_let(&out);
    let list = find_first(lets, SyntaxKind::ListPattern).expect("ListPattern");
    assert!(find_first(list, SyntaxKind::IdentPattern).is_some());
}

#[test]
fn list_pattern_head_rest_parses() {
    let out = parse_str("mod M\nfn f() { let [x, ..rest] = xs; }\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let lets = first_let(&out);
    let list = find_first(lets, SyntaxKind::ListPattern).expect("ListPattern");
    assert!(find_first(list, SyntaxKind::RestPattern).is_some());
}

#[test]
fn list_pattern_init_last_parses() {
    let out = parse_str("mod M\nfn f() { let [..init, y] = xs; }\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let lets = first_let(&out);
    let list = find_first(lets, SyntaxKind::ListPattern).expect("ListPattern");
    assert!(find_first(list, SyntaxKind::RestPattern).is_some());
}

#[test]
fn list_pattern_with_nested_cons_parses() {
    // Doc example: `[Some(first), ..]` — every element is a pattern.
    let out = parse_str("mod M\nfn f() { let [Some(first), ..] = xs; }\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let lets = first_let(&out);
    let list = find_first(lets, SyntaxKind::ListPattern).expect("ListPattern");
    assert!(find_first(list, SyntaxKind::ConsPattern).is_some());
    assert!(find_first(list, SyntaxKind::RestPattern).is_some());
}

// -- TypeAssertPattern ------------------------------------------------

#[test]
fn type_assert_pattern_at_let_binding_replaces_slice12_annotation() {
    // `let x: Int = 1;` — the slice-12 type-annotation slot is now
    // a TypeAssertPattern. The slice-12 test
    // `let_stmt_with_type_annotation_carries_type_expr` keeps passing
    // because find_first(TypeExpr) walks recursively into the
    // TypeAssertPattern.
    let out = parse_str("mod M\nfn f() -> Int { let x: Int = 1; x }\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let lets = first_let(&out);
    let ta = find_first(lets, SyntaxKind::TypeAssertPattern).expect("TypeAssertPattern");
    assert!(find_first(ta, SyntaxKind::IdentPattern).is_some());
    assert!(find_first(ta, SyntaxKind::TypeExpr).is_some());
}

#[test]
fn type_assert_pattern_with_path_type_parses() {
    // From docs: `s: String` is a type-asserting pattern. Here we use
    // a multi-segment path type to also exercise type-path nesting.
    let out = parse_str("mod M\nfn f() { let s: Net::Host = h; }\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let lets = first_let(&out);
    let ta = find_first(lets, SyntaxKind::TypeAssertPattern).expect("TypeAssertPattern");
    let ty = find_first(ta, SyntaxKind::TypeExpr).expect("TypeExpr");
    let path = find_first(ty, SyntaxKind::TypePath).expect("TypePath");
    let idents: usize = path
        .children
        .iter()
        .filter(|c| matches!(c, ck_syntax::SyntaxChild::Token(t) if t.kind == SyntaxKind::Ident))
        .count();
    assert_eq!(idents, 2);
}

// -- Error recovery ---------------------------------------------------

#[test]
fn let_with_no_pattern_emits_e0053_only() {
    // `let = 1;` — no pattern start, parse_let_stmt's guard fires E0053
    // directly and does NOT call parse_pattern, so E0056 doesn't
    // double-up with E0053.
    let out = parse_str("mod M\nfn f() { let = 1; }\n");
    let cs = codes(&out);
    assert!(cs.contains(&"E0053"), "codes={cs:?}");
    assert!(!cs.contains(&"E0056"), "codes={cs:?}");
}

#[test]
fn unterminated_list_pattern_emits_e0057() {
    let out = parse_str("mod M\nfn f() { let [x, y = z; }\n");
    assert!(codes(&out).contains(&"E0057"), "codes={:?}", codes(&out));
}

#[test]
fn unterminated_pattern_arg_list_emits_e0058() {
    let out = parse_str("mod M\nfn f() { let Some(x = y; }\n");
    assert!(codes(&out).contains(&"E0058"), "codes={:?}", codes(&out));
}

#[test]
fn unterminated_field_pattern_list_emits_e0059() {
    let out = parse_str("mod M\nfn f() { let Point { x = p; }\n");
    assert!(codes(&out).contains(&"E0059"), "codes={:?}", codes(&out));
}

#[test]
fn stray_token_in_field_pattern_list_emits_e0060() {
    // A literal where a field name should be — E0060 says "expected
    // field name or `..`".
    let out = parse_str("mod M\nfn f() { let Point { 42 } = p; }\n");
    assert!(codes(&out).contains(&"E0060"), "codes={:?}", codes(&out));
}

#[test]
fn missing_pattern_in_arg_list_emits_e0056() {
    // `Some(, x)` — the comma marks an empty pattern slot; parse_pattern
    // emits E0056 at the comma's position.
    let out = parse_str("mod M\nfn f() { let Some(, x) = y; }\n");
    assert!(codes(&out).contains(&"E0056"), "codes={:?}", codes(&out));
}

// -- Byte-completeness across pattern shapes --------------------------

#[test]
fn pattern_tree_is_byte_complete() {
    for src in [
        // happy paths
        "mod M\nfn f() { let x = 1; }\n",
        "mod M\nfn f() { let _ = 1; }\n",
        "mod M\nfn f() { let 42 = x; }\n",
        "mod M\nfn f() { let Some(x) = y; }\n",
        "mod M\nfn f() { let Point { x, y } = p; }\n",
        "mod M\nfn f() { let Point { x: a, y: b } = p; }\n",
        "mod M\nfn f() { let User { name, .. } = u; }\n",
        "mod M\nfn f() { let FileErr::NotFound = e; }\n",
        "mod M\nfn f() { let Some(Point { x, y }) = z; }\n",
        "mod M\nfn f() { let [] = xs; }\n",
        "mod M\nfn f() { let [x, ..rest] = xs; }\n",
        "mod M\nfn f() { let [..init, y] = xs; }\n",
        "mod M\nfn f() { let [Some(first), ..] = xs; }\n",
        "mod M\nfn f() { let x: Int = 1; }\n",
        "mod M\nfn f() { let s: Net::Host = h; }\n",
        // error recoveries — round-trip must still hold per the
        // lossless-CST contract.
        "mod M\nfn f() { let = 1; }\n",
        "mod M\nfn f() { let [x, y = z; }\n",
        "mod M\nfn f() { let Some(x = y; }\n",
        "mod M\nfn f() { let Point { x = p; }\n",
        "mod M\nfn f() { let Point { 42 } = p; }\n",
        "mod M\nfn f() { let Some(, x) = y; }\n",
    ] {
        let out = parse_str(src);
        let rendered = ck_syntax::cst_to_source(&out.tree, src);
        assert_eq!(rendered, src, "round-trip failed for {src:?}");
    }
}
