//! `TraitDecl` production tests (slice 8).

use super::*;
use ck_lex::SyntaxKind;

#[test]
fn trait_single_method_parses_cleanly() {
    let out = parse_str("mod M\ntrait Show<T> {\n  fn show(t: T) -> String\n}\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let t = find_first(&out.tree, SyntaxKind::TraitDecl).expect("TraitDecl");
    assert!(find_first(t, SyntaxKind::GenericParams).is_some());
    let methods: Vec<_> = t
        .children
        .iter()
        .filter_map(|c| match c {
            ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::TraitMethod => Some(n),
            _ => None,
        })
        .collect();
    assert_eq!(methods.len(), 1);
    let m = methods[0];
    assert!(find_first(m, SyntaxKind::ParamList).is_some());
    assert!(find_first(m, SyntaxKind::ReturnType).is_some());
    // A trait method must not carry a Block: the trait body is signatures
    // only ([docs/traits.md](../../../../docs/traits.md)).
    assert!(find_first(m, SyntaxKind::Block).is_none());
}

#[test]
fn trait_multi_method_parses() {
    let out = parse_str(
        "mod M\ntrait Iter<It, Item> {\n  fn next(it: It) -> Option<Item>\n  fn empty() -> It\n}\n",
    );
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let t = find_first(&out.tree, SyntaxKind::TraitDecl).expect("TraitDecl");
    let methods: usize = t
        .children
        .iter()
        .filter(
            |c| matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::TraitMethod),
        )
        .count();
    assert_eq!(methods, 2);
}

#[test]
fn trait_method_with_effect_clause_parses() {
    let out = parse_str("mod M\ntrait Sink<T> {\n  fn write(t: T) -> Unit effect File\n}\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let m = find_first(&out.tree, SyntaxKind::TraitMethod).expect("TraitMethod");
    assert!(find_first(m, SyntaxKind::EffectClause).is_some());
}

#[test]
fn trait_const_member_parses_cleanly() {
    // A trait const member (`plan_literals` §2): `const markers: List<Marker, 4>`
    // — a required compile-time slot, mandatory type, NO initializer, no `;`.
    let out = parse_str(
        "mod M\ntrait Literal<T> {\n  const markers: List<Marker, 4>\n  const pattern: Pattern\n  fn from_literal(caps: Captures) -> T\n}\n",
    );
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let t = find_first(&out.tree, SyntaxKind::TraitDecl).expect("TraitDecl");
    let consts: usize = t
        .children
        .iter()
        .filter(
            |c| matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::TraitConst),
        )
        .count();
    assert_eq!(consts, 2);
    // The const carries its type; a trait method still projects alongside it.
    let c = find_first(t, SyntaxKind::TraitConst).expect("TraitConst");
    assert!(find_first(c, SyntaxKind::TypeExpr).is_some());
    assert!(find_first(t, SyntaxKind::TraitMethod).is_some());
}

#[test]
fn trait_const_with_initializer_is_rejected() {
    // NEGATIVE: a trait const is a required slot, not a definition — a value on
    // it is a parse error. The `= [ … ]` tail falls to the body loop as a stray
    // token (E0040), keeping a trait const a signature.
    let out = parse_str("mod M\ntrait Literal<T> {\n  const markers: List<Marker, 4> = []\n}\n");
    assert!(
        out.diagnostics.iter().any(|d| d.code == "E0040"),
        "expected E0040 on a trait const with an initializer, got: {:?}",
        out.diagnostics
    );
}

#[test]
fn trait_empty_body_parses() {
    let out = parse_str("mod M\ntrait Marker<T> {}\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let t = find_first(&out.tree, SyntaxKind::TraitDecl).expect("TraitDecl");
    assert!(find_first(t, SyntaxKind::TraitMethod).is_none());
}

#[test]
fn trait_missing_name_emits_e0037() {
    let out = parse_str("mod M\ntrait {\n  fn f(x: Int) -> Int\n}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0037"), "codes={codes:?}");
}

#[test]
fn trait_missing_open_brace_emits_e0038() {
    // Recovery: a following `trait` decl must still parse.
    let out = parse_str("mod M\ntrait Foo\ntrait Bar { fn b(x: Int) -> Int }\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0038"), "codes={codes:?}");
    let traits: usize = out
        .tree
        .children
        .iter()
        .filter(|c| matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::TraitDecl))
        .count();
    assert_eq!(traits, 2);
}

#[test]
fn trait_unterminated_body_emits_e0039() {
    let out = parse_str("mod M\ntrait Foo {\n  fn f(x: Int) -> Int\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0039"), "codes={codes:?}");
}

#[test]
fn trait_stray_token_in_body_emits_e0040() {
    let out = parse_str("mod M\ntrait Foo {\n  42\n  fn f(x: Int) -> Int\n}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0040"), "codes={codes:?}");
    // Recovery: the trailing method must still surface.
    let t = find_first(&out.tree, SyntaxKind::TraitDecl).expect("TraitDecl");
    assert!(find_first(t, SyntaxKind::TraitMethod).is_some());
}

#[test]
fn trait_method_missing_name_emits_e0041() {
    let out = parse_str("mod M\ntrait Foo {\n  fn (x: Int) -> Int\n}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0041"), "codes={codes:?}");
}

#[test]
fn trait_stray_inner_block_brace_balances() {
    // A user accidentally writes a method body inside the trait. The
    // stray `{ ... }` must be brace-balanced as one Error region — if
    // the trait body consumed the inner `}` as its own close, the
    // outer `}` would dangle and the next top-level decl would mis-
    // parse.
    let out = parse_str("mod M\ntrait Foo {\n  fn f(x: Int) -> Int { x }\n}\nfn next() {}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0040"), "codes={codes:?}");
    // Both the trait and the trailing fn must still be present.
    assert!(find_first(&out.tree, SyntaxKind::TraitDecl).is_some());
    let fns: usize = out
        .tree
        .children
        .iter()
        .filter(|c| matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::FnDecl))
        .count();
    assert_eq!(fns, 1);
}

#[test]
fn trait_tree_is_byte_complete() {
    let src =
        "mod M\ntrait Iter<It, Item> {\n  fn next(it: It) -> Option<Item>\n  fn empty() -> It\n}\n";
    let out = parse_str(src);
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let covered = covered_bytes(&out.tree);
    assert_eq!(covered, src.len());
}

/// Helper: count direct children of `trait` decl `t` that are `kind`.
fn count_children(t: &ck_syntax::SyntaxNode, kind: SyntaxKind) -> usize {
    t.children
        .iter()
        .filter(|c| matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == kind))
        .count()
}

#[test]
fn trait_body_field_parses_cleanly() {
    // A field-only trait — the `Error` / `Identified` shape (no type
    // parameter, no methods): a body field is a `RecordField` slot.
    let out = parse_str("mod M\ntrait Identified {\n  id: u64\n}\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let t = find_first(&out.tree, SyntaxKind::TraitDecl).expect("TraitDecl");
    assert_eq!(count_children(t, SyntaxKind::RecordField), 1);
    assert_eq!(count_children(t, SyntaxKind::TraitMethod), 0);
    // The field reuses the record-field shape: Ident name + TypeExpr type.
    let field = find_first(t, SyntaxKind::RecordField).expect("RecordField");
    assert!(find_first(field, SyntaxKind::TypeExpr).is_some());
}

#[test]
fn trait_fields_and_methods_interleave() {
    let out = parse_str(
        "mod M\ntrait Sized<T> {\n  size: Size\n  fn size_of(c: T) -> Size\n  unit: Bool\n}\n",
    );
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let t = find_first(&out.tree, SyntaxKind::TraitDecl).expect("TraitDecl");
    assert_eq!(count_children(t, SyntaxKind::RecordField), 2);
    assert_eq!(count_children(t, SyntaxKind::TraitMethod), 1);
}

#[test]
fn trait_with_fields_is_byte_complete() {
    let src = "mod M\ntrait Timestamped {\n  at: Instant\n  fn touch(t: Instant) -> Unit\n}\n";
    let out = parse_str(src);
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    assert_eq!(covered_bytes(&out.tree), src.len());
}

#[test]
fn trait_field_missing_colon_emits_e0018() {
    // A field's `:` is mandatory — the same E0018 a record field fires,
    // since trait fields reuse `parse_record_field`.
    let out = parse_str("mod M\ntrait Bad {\n  id u64\n}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0018"), "codes={codes:?}");
}

#[test]
fn trait_method_named_not_parses_as_identifier() {
    // `not` is contextual in name position (owner 2026-07-18): the roster's
    // `trait Not<T> { fn not(a: T) -> T }` must parse with `not` as an
    // ordinary method name (re-tagged `Ident`, never the `Not` keyword).
    let out = parse_str("mod M\ntrait Not<T> {\n  fn not(a: T) -> T\n}\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let t = find_first(&out.tree, SyntaxKind::TraitDecl).expect("TraitDecl");
    let m = find_first(t, SyntaxKind::TraitMethod).expect("TraitMethod");
    let name_tokens: Vec<_> = m
        .children
        .iter()
        .filter_map(|c| match c {
            ck_syntax::SyntaxChild::Token(tok) => Some(tok.kind),
            ck_syntax::SyntaxChild::Node(_) => None,
        })
        .collect();
    assert!(
        name_tokens.contains(&SyntaxKind::Ident),
        "tokens={name_tokens:?}"
    );
    assert!(
        !name_tokens.contains(&SyntaxKind::Not),
        "tokens={name_tokens:?}"
    );
}
