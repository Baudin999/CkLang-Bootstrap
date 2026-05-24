//! `EffectDecl` / `EffectOp` production tests (slice 26).

use super::*;
use ck_lex::SyntaxKind;

#[test]
fn effect_single_op_parses_cleanly() {
    let out = parse_str("mod M\neffect Time {\n  fn now() -> Instant\n}\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let e = find_first(&out.tree, SyntaxKind::EffectDecl).expect("EffectDecl");
    let ops: Vec<_> = e
        .children
        .iter()
        .filter_map(|c| match c {
            ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::EffectOp => Some(n),
            _ => None,
        })
        .collect();
    assert_eq!(ops.len(), 1);
    let op = ops[0];
    assert!(find_first(op, SyntaxKind::ParamList).is_some());
    assert!(find_first(op, SyntaxKind::ReturnType).is_some());
    // An effect operation is a signature only — no Block body.
    assert!(find_first(op, SyntaxKind::Block).is_none());
}

#[test]
fn effect_multi_op_parses() {
    let out = parse_str(
        "mod M\neffect File {\n  fn read(p: Path) -> Bytes\n  fn write(p: Path, b: Bytes) -> Unit\n  fn exists(p: Path) -> Bool\n}\n",
    );
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let e = find_first(&out.tree, SyntaxKind::EffectDecl).expect("EffectDecl");
    let ops = e
        .children
        .iter()
        .filter(|c| matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::EffectOp))
        .count();
    assert_eq!(ops, 3);
}

#[test]
fn effect_op_with_generics_parses() {
    // `Panic::raise<T>` — the operation carries its own type parameters,
    // reusing the shared generic-params production.
    let out = parse_str("mod M\neffect Panic {\n  fn raise<T>(payload: T) -> Nothing\n}\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let op = find_first(&out.tree, SyntaxKind::EffectOp).expect("EffectOp");
    assert!(find_first(op, SyntaxKind::GenericParams).is_some());
}

#[test]
fn effect_op_overloads_parse_without_complaint() {
    // Effect declarations are the one place op-name overloads are allowed;
    // the parser accepts repeated names and leaves the rule to the resolver.
    let out = parse_str(
        "mod M\neffect Panic {\n  fn raise<T>(payload: T) -> Nothing\n  fn raise<T>(payload: T, cause: Err) -> Nothing\n}\n",
    );
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let e = find_first(&out.tree, SyntaxKind::EffectDecl).expect("EffectDecl");
    let ops = e
        .children
        .iter()
        .filter(|c| matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::EffectOp))
        .count();
    assert_eq!(ops, 2);
}

#[test]
fn effect_op_with_effect_clause_parses() {
    let out = parse_str("mod M\neffect Cache {\n  fn flush() -> Unit effect File\n}\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let op = find_first(&out.tree, SyntaxKind::EffectOp).expect("EffectOp");
    assert!(find_first(op, SyntaxKind::EffectClause).is_some());
}

#[test]
fn effect_marker_with_generics_parses() {
    // A marker effect has no operations — just a generic-parameterised
    // name and (eventually) a test block. The empty body is well-formed.
    let out = parse_str("mod M\neffect Alloc<Ctx> {}\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let e = find_first(&out.tree, SyntaxKind::EffectDecl).expect("EffectDecl");
    assert!(find_first(e, SyntaxKind::GenericParams).is_some());
    assert!(find_first(e, SyntaxKind::EffectOp).is_none());
}

#[test]
fn effect_missing_name_emits_e0087() {
    let out = parse_str("mod M\neffect {\n  fn now() -> Instant\n}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0087"), "codes={codes:?}");
}

#[test]
fn effect_missing_open_brace_emits_e0088() {
    // Recovery: the following effect decl must still parse.
    let out = parse_str("mod M\neffect Foo\neffect Bar { fn b() -> Unit }\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0088"), "codes={codes:?}");
    let effects = out
        .tree
        .children
        .iter()
        .filter(
            |c| matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::EffectDecl),
        )
        .count();
    assert_eq!(effects, 2);
}

#[test]
fn effect_unterminated_body_emits_e0089() {
    let out = parse_str("mod M\neffect Foo {\n  fn now() -> Instant\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0089"), "codes={codes:?}");
}

#[test]
fn effect_stray_token_in_body_emits_e0090() {
    let out = parse_str("mod M\neffect Foo {\n  42\n  fn now() -> Instant\n}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0090"), "codes={codes:?}");
    // Recovery: the trailing op must still surface.
    let e = find_first(&out.tree, SyntaxKind::EffectDecl).expect("EffectDecl");
    assert!(find_first(e, SyntaxKind::EffectOp).is_some());
}

#[test]
fn effect_op_missing_name_emits_e0091() {
    let out = parse_str("mod M\neffect Foo {\n  fn () -> Unit\n}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0091"), "codes={codes:?}");
}

#[test]
fn effect_dispatches_test_block_to_real_production() {
    // Slice 27 replaced the slice-26 brace-balanced E0090 recovery for a
    // `test` block with a real `TestBlock` production. The operations
    // around it, the test block itself, and the trailing decl all parse
    // cleanly — no E0090. (A state-field initial value is mandatory, so
    // the field carries one.)
    let out = parse_str(
        "mod M\neffect Log {\n  fn info(line: String) -> Unit\n  test {\n    state { entries: List<String> = [] }\n  }\n}\nfn next() {}\n",
    );
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let e = find_first(&out.tree, SyntaxKind::EffectDecl).expect("EffectDecl");
    assert!(find_first(e, SyntaxKind::EffectOp).is_some());
    assert!(find_first(e, SyntaxKind::TestBlock).is_some());
    // The test block did not swallow the trailing fn.
    let fns = out
        .tree
        .children
        .iter()
        .filter(|c| matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::FnDecl))
        .count();
    assert_eq!(fns, 1);
}

#[test]
fn effect_tree_is_byte_complete() {
    let src =
        "mod M\neffect File {\n  fn read(p: Path) -> Bytes\n  fn exists(p: Path) -> Bool\n}\n";
    let out = parse_str(src);
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    assert_eq!(covered_bytes(&out.tree), src.len());
}
