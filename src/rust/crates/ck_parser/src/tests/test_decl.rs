//! `TestDecl` / `TestBlock` / `StateBlock` / `StateField` / `SeedFn`
//! production tests (slice 27).

use super::*;
use ck_lex::SyntaxKind;

// -- Top-level `test fn` ----------------------------------------------

#[test]
fn test_fn_parses_cleanly() {
    let out = parse_str("mod M\ntest fn say_hello(l: Log) {\n  say_hello(\"Vincent\")\n}\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let td = find_first(&out.tree, SyntaxKind::TestDecl).expect("TestDecl");
    // A test function wraps a full `FnDecl`: signature slots + body.
    let fnd = find_first(td, SyntaxKind::FnDecl).expect("FnDecl inside TestDecl");
    assert!(find_first(fnd, SyntaxKind::ParamList).is_some());
    assert!(find_first(fnd, SyntaxKind::Block).is_some());
}

#[test]
fn test_fn_with_return_and_effect_clause_parses() {
    let out = parse_str("mod M\ntest fn checks() -> Unit effect Log {\n  ok\n}\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let fnd = find_first(&out.tree, SyntaxKind::FnDecl).expect("FnDecl");
    assert!(find_first(fnd, SyntaxKind::ReturnType).is_some());
    assert!(find_first(fnd, SyntaxKind::EffectClause).is_some());
}

#[test]
fn test_without_fn_emits_e0092_and_recovers() {
    // `test {` at top level is malformed — a test block only lives inside
    // an effect/actor. E0092 names the missing `fn`; the surrounding
    // top-level recovery brace-balances the stray block and the trailing
    // record still parses.
    let out = parse_str("mod M\ntest {}\nrecord Bar { y: Int }\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0092"), "codes={codes:?}");
    assert!(find_first(&out.tree, SyntaxKind::RecordDecl).is_some());
}

// -- Bundled `test { }` mock block ------------------------------------

#[test]
fn effect_test_block_with_all_members_parses() {
    let out = parse_str(
        "mod M\neffect Log {\n  fn info(line: String) -> Unit\n  test {\n    state { entries: List<String> = [] }\n    fn info(line: String) -> Unit { entries.append(line) }\n    seed fn clear() -> Unit { entries.clear() }\n  }\n}\n",
    );
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let e = find_first(&out.tree, SyntaxKind::EffectDecl).expect("EffectDecl");
    // The operation signature before the test block still parses.
    assert!(find_first(e, SyntaxKind::EffectOp).is_some());
    let tb = find_first(e, SyntaxKind::TestBlock).expect("TestBlock");
    assert!(find_first(tb, SyntaxKind::StateBlock).is_some());
    assert!(find_first(tb, SyntaxKind::StateField).is_some());
    assert!(find_first(tb, SyntaxKind::SeedFn).is_some());
    // The operation body (a full `fn`) is a bare FnDecl member.
    assert!(find_first(tb, SyntaxKind::FnDecl).is_some());
}

#[test]
fn marker_effect_empty_state_block_parses() {
    // The canonical marker effect: `effect Alloc<Ctx> { test { state {} } }`.
    let out = parse_str("mod M\neffect Alloc<Ctx> {\n  test { state {} }\n}\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let tb = find_first(&out.tree, SyntaxKind::TestBlock).expect("TestBlock");
    let sb = find_first(tb, SyntaxKind::StateBlock).expect("StateBlock");
    // An empty state block has no fields.
    assert!(find_first(sb, SyntaxKind::StateField).is_none());
}

#[test]
fn state_block_multi_field_parses() {
    let out = parse_str(
        "mod M\neffect Time {\n  fn now() -> Instant\n  test {\n    state {\n      offset: Int = 0\n      frozen: Bool = false\n    }\n  }\n}\n",
    );
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let sb = find_first(&out.tree, SyntaxKind::StateBlock).expect("StateBlock");
    let fields = sb
        .children
        .iter()
        .filter(
            |c| matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::StateField),
        )
        .count();
    assert_eq!(fields, 2);
}

#[test]
fn seed_fn_wraps_fn_decl() {
    let out = parse_str(
        "mod M\neffect Log {\n  test {\n    seed fn count() -> Int { entries.length }\n  }\n}\n",
    );
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let seed = find_first(&out.tree, SyntaxKind::SeedFn).expect("SeedFn");
    let fnd = find_first(seed, SyntaxKind::FnDecl).expect("FnDecl inside SeedFn");
    assert!(find_first(fnd, SyntaxKind::Block).is_some());
}

// -- Recovery ----------------------------------------------------------

#[test]
fn effect_with_test_block_then_trailing_decl_parses() {
    // The test block must not swallow the following top-level declaration.
    let out = parse_str("mod M\neffect Log {\n  test { state { n: Int = 0 } }\n}\nfn next() {}\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let fns = out
        .tree
        .children
        .iter()
        .filter(|c| matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::FnDecl))
        .count();
    assert_eq!(fns, 1);
}

#[test]
fn test_block_missing_open_brace_emits_e0093() {
    let out = parse_str("mod M\neffect Log {\n  test\n}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0093"), "codes={codes:?}");
}

#[test]
fn test_block_unterminated_emits_e0094() {
    let out = parse_str("mod M\neffect Log {\n  test {\n    state {}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0094"), "codes={codes:?}");
}

#[test]
fn test_block_stray_token_emits_e0095() {
    let out = parse_str("mod M\neffect Log {\n  test {\n    42\n    state {}\n  }\n}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0095"), "codes={codes:?}");
    // Recovery: the state block after the stray token still surfaces.
    assert!(find_first(&out.tree, SyntaxKind::StateBlock).is_some());
}

#[test]
fn state_block_missing_open_brace_emits_e0096() {
    let out = parse_str("mod M\neffect Log {\n  test {\n    state\n  }\n}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0096"), "codes={codes:?}");
}

#[test]
fn state_block_unterminated_emits_e0097() {
    let out = parse_str("mod M\neffect Log {\n  test {\n    state {\n      n: Int = 0\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0097"), "codes={codes:?}");
}

#[test]
fn state_block_stray_token_emits_e0098() {
    let out = parse_str("mod M\neffect Log {\n  test {\n    state { 42 n: Int = 0 }\n  }\n}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0098"), "codes={codes:?}");
    // Recovery: the real field after the stray token still parses.
    assert!(find_first(&out.tree, SyntaxKind::StateField).is_some());
}

#[test]
fn state_field_missing_colon_emits_e0099() {
    let out = parse_str("mod M\neffect Log {\n  test {\n    state { n Int = 0 }\n  }\n}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0099"), "codes={codes:?}");
}

#[test]
fn state_field_missing_value_emits_e0100() {
    // A state field is a binding; the initial value is mandatory.
    let out = parse_str("mod M\neffect Log {\n  test {\n    state { n: Int }\n  }\n}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0100"), "codes={codes:?}");
}

// -- `seed` is a hard keyword (slice 30) ------------------------------

#[test]
fn seed_outside_test_block_is_a_keyword_not_an_ident() {
    // Slice 30 promoted `seed` from a contextual identifier to a hard
    // keyword. A bare `seed` at the top level (where an `Ident` would
    // start a record / data / fn / const declaration) must now lex as
    // the `Seed` keyword, which the top-level dispatch does not accept,
    // so an unexpected-token error surfaces. Pre-slice-30 this source
    // would have lexed `seed` as a plain identifier and the dispatch
    // would have produced a *different* shape of diagnostic.
    let out = parse_str("mod M\nseed = 0\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(
        codes.contains(&"E0013"),
        "expected top-level unexpected-token recovery, got {codes:?}",
    );
}

// -- Lossless CST ------------------------------------------------------

#[test]
fn test_decl_tree_is_byte_complete() {
    let src = "mod M\ntest fn t(l: Log) {\n  go()\n}\n";
    let out = parse_str(src);
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    assert_eq!(covered_bytes(&out.tree), src.len());
}

#[test]
fn test_block_tree_is_byte_complete() {
    let src = "mod M\neffect Log {\n  fn info(l: String) -> Unit\n  test {\n    state { n: Int = 0 }\n    seed fn reset() -> Unit { clear() }\n  }\n}\n";
    let out = parse_str(src);
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    assert_eq!(covered_bytes(&out.tree), src.len());
}
