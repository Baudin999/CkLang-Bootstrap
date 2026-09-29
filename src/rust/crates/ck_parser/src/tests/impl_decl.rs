//! `ImplDecl` production tests (slice 9 — unified `<T>` form,
//! todo #4 locked 2026-05-21).

use super::*;
use ck_lex::SyntaxKind;

#[test]
fn impl_single_param_parses_cleanly() {
    let out = parse_str("mod M\nimpl Show<Point> {\n  fn show(p: Point) -> String { p.x }\n}\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let i = find_first(&out.tree, SyntaxKind::ImplDecl).expect("ImplDecl");
    // Trait name is a TypePath at the ImplDecl level (not wrapped in
    // TypeExpr) per the locked grammar shape.
    assert!(find_first(i, SyntaxKind::TypePath).is_some());
    assert!(find_first(i, SyntaxKind::GenericArgs).is_some());
    let methods: usize = i
        .children
        .iter()
        .filter(|c| matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::FnDecl))
        .count();
    assert_eq!(methods, 1);
}

#[test]
fn impl_const_member_parses_cleanly() {
    fn has_pattern_lit(node: &ck_syntax::SyntaxNode) -> bool {
        node.children.iter().any(|c| match c {
            ck_syntax::SyntaxChild::Token(t) => t.kind == SyntaxKind::PatternLit,
            ck_syntax::SyntaxChild::Node(n) => has_pattern_lit(n),
        })
    }
    // Impl const members (`plan_literals` §2): `const markers = [ … ]` (no type,
    // trait slot fixes it) and `const pattern = ` …` ` (a backtick pattern
    // literal). Block-style — no `;` — beside the impl method.
    let out = parse_str(
        "mod M\nimpl Literal<Color> {\n  const markers = [ Marker::Prefix(\"#\") ]\n  const pattern = `<rgb: hex{6}>`\n  fn from_literal(c: Captures) -> Color { c }\n}\n",
    );
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let i = find_first(&out.tree, SyntaxKind::ImplDecl).expect("ImplDecl");
    let consts: usize = i
        .children
        .iter()
        .filter(|c| matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::ImplConst))
        .count();
    assert_eq!(consts, 2);
    // The impl method still projects alongside the consts.
    assert!(find_first(i, SyntaxKind::FnDecl).is_some());
    // The `const pattern` initializer parses its backtick body to a `PatternLit`
    // token somewhere in the impl subtree.
    assert!(
        has_pattern_lit(i),
        "expected a PatternLit token inside the impl's const initializers"
    );
}

#[test]
fn impl_const_with_type_annotation_parses() {
    // The optional `: Type` annotation is accepted (like a module `const`, but
    // no trailing `;`).
    let out = parse_str(
        "mod M\nimpl Literal<Color> {\n  const markers: List<Marker, 4> = [ Marker::Prefix(\"#\") ]\n}\n",
    );
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let c = find_first(&out.tree, SyntaxKind::ImplConst).expect("ImplConst");
    assert!(find_first(c, SyntaxKind::TypeExpr).is_some());
}

#[test]
fn impl_const_without_initializer_is_rejected() {
    // NEGATIVE: an impl const supplies a value — a bare `const markers: T` with
    // no `= expr` is a parse error (E0085, missing `=`).
    let out = parse_str("mod M\nimpl Literal<Color> {\n  const markers: List<Marker, 4>\n}\n");
    assert!(
        out.diagnostics.iter().any(|d| d.code == "E0085"),
        "expected E0085 on an impl const missing its initializer, got: {:?}",
        out.diagnostics
    );
}

#[test]
fn impl_multi_param_parses() {
    let out = parse_str(
        "mod M\nimpl Iter<MyIter, u32> {\n  fn next(it: MyIter) -> Option<u32> { None }\n  fn empty() -> MyIter { x }\n}\n",
    );
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let i = find_first(&out.tree, SyntaxKind::ImplDecl).expect("ImplDecl");
    let args = find_first(i, SyntaxKind::GenericArgs).expect("GenericArgs");
    // Two TypeExpr children for `MyIter` and `u32`.
    let arg_types: usize = args
        .children
        .iter()
        .filter(|c| matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::TypeExpr))
        .count();
    assert_eq!(arg_types, 2);
    let methods: usize = i
        .children
        .iter()
        .filter(|c| matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::FnDecl))
        .count();
    assert_eq!(methods, 2);
}

#[test]
fn impl_with_a_binder_list_parses() {
    // R10's element-generic head: the `<T>` list precedes the trait path and
    // is the same `GenericParams` production every declaration uses, so
    // `ck_syntax::generic_params` reads it off the impl like any other.
    let out = parse_str(
        "mod M\nimpl<T> Collection<List<T, n>, T> {\n  fn len(c: List<T, n>) -> usize { 0 }\n}\n",
    );
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let i = find_first(&out.tree, SyntaxKind::ImplDecl).expect("ImplDecl");
    let binders = ck_syntax::generic_params(i);
    assert_eq!(binders.len(), 1);
    assert!(binders[0].annotation().is_none(), "`T` binds a type");
    assert!(find_first(i, SyntaxKind::GenericArgs).is_some());
}

#[test]
fn impl_empty_body_parses() {
    let out = parse_str("mod M\nimpl Marker<Point> {}\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let i = find_first(&out.tree, SyntaxKind::ImplDecl).expect("ImplDecl");
    assert!(find_first(i, SyntaxKind::FnDecl).is_none());
}

#[test]
fn impl_path_trait_name_parses() {
    // The trait name accepts a `::` path: `impl std::Show<Point>`.
    let out =
        parse_str("mod M\nimpl std::Show<Point> {\n  fn show(p: Point) -> String { p.x }\n}\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    assert!(find_first(&out.tree, SyntaxKind::ImplDecl).is_some());
}

#[test]
fn impl_missing_trait_name_emits_e0042() {
    let out = parse_str("mod M\nimpl <Point> {\n  fn show(p: Point) -> String { x }\n}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0042"), "codes={codes:?}");
}

#[test]
fn impl_missing_type_args_emits_e0043() {
    // Bare `impl Show { ... }` is a parse error: every impl must carry
    // a `<...>` type-argument list (locked 2026-05-21 per todo #4).
    let out = parse_str("mod M\nimpl Show {\n  fn show(p: Point) -> String { x }\n}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0043"), "codes={codes:?}");
}

#[test]
fn impl_missing_open_brace_emits_e0044() {
    // Recovery: a following `impl` decl must still parse.
    let out = parse_str("mod M\nimpl Show<A>\nimpl Show<B> { fn show(b: B) -> String { x } }\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0044"), "codes={codes:?}");
    let impls: usize = out
        .tree
        .children
        .iter()
        .filter(|c| matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::ImplDecl))
        .count();
    assert_eq!(impls, 2);
}

#[test]
fn impl_unterminated_body_emits_e0045() {
    let out = parse_str("mod M\nimpl Show<Point> {\n  fn show(p: Point) -> String { x }\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0045"), "codes={codes:?}");
}

#[test]
fn impl_stray_token_in_body_emits_e0046() {
    let out =
        parse_str("mod M\nimpl Show<Point> {\n  42\n  fn show(p: Point) -> String { x }\n}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0046"), "codes={codes:?}");
    // Recovery: the trailing method must still surface.
    let i = find_first(&out.tree, SyntaxKind::ImplDecl).expect("ImplDecl");
    assert!(find_first(i, SyntaxKind::FnDecl).is_some());
}

#[test]
fn impl_stray_bare_block_brace_balances() {
    // A stray `{...}` between methods must brace-balance as one Error
    // region — without that, the inner `}` would be consumed as the
    // impl body's close and the trailing top-level `fn` would mis-parse.
    let out = parse_str(
        "mod M\nimpl Show<Point> {\n  { 42 }\n  fn show(p: Point) -> String { x }\n}\nfn next() {}\n",
    );
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0046"), "codes={codes:?}");
    let i = find_first(&out.tree, SyntaxKind::ImplDecl).expect("ImplDecl");
    assert!(find_first(i, SyntaxKind::FnDecl).is_some());
    // The trailing free function must still parse cleanly at top level.
    let fns_at_top: usize = out
        .tree
        .children
        .iter()
        .filter(|c| matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::FnDecl))
        .count();
    assert_eq!(fns_at_top, 1);
}

#[test]
fn impl_method_named_not_parses_as_identifier() {
    // `not` is contextual in name position (owner 2026-07-18): the roster's
    // `impl Not<Bool> { fn not(...) = ... }` must parse with `not` as an
    // ordinary method name, re-tagged `Ident` in the CST (never the `Not`
    // keyword token), so downstream name-readers see a plain identifier.
    let out =
        parse_str("mod M\nimpl Not<Bool> { fn not(a: Bool) -> Bool = Floor::ieq(a, false) }\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let i = find_first(&out.tree, SyntaxKind::ImplDecl).expect("ImplDecl");
    let f = find_first(i, SyntaxKind::FnDecl).expect("FnDecl");
    // The fn's direct tokens are `fn` + the name; the name must be `Ident`,
    // and no `Not` keyword token may appear in the name slot.
    let name_tokens: Vec<_> = f
        .children
        .iter()
        .filter_map(|c| match c {
            ck_syntax::SyntaxChild::Token(t) => Some(t.kind),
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

#[test]
fn impl_tree_is_byte_complete() {
    let src = "mod M\nimpl Iter<MyIter, u32> {\n  fn next(it: MyIter) -> Option<u32> { None }\n  fn empty() -> MyIter { x }\n}\n";
    let out = parse_str(src);
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let covered = covered_bytes(&out.tree);
    assert_eq!(covered, src.len());
}
