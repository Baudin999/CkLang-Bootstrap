//! `ActorDecl` and its slot productions (slice 29): `const` / `uses` /
//! `spawn` / `receive` / `state` / `despawn` / `test` / `http` / `fn`.

use super::*;
use ck_lex::SyntaxKind;

// -- Happy paths ------------------------------------------------------

#[test]
fn empty_actor_parses_cleanly() {
    let out = parse_str("mod M\nactor Worker {}\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    assert!(find_first(&out.tree, SyntaxKind::ActorDecl).is_some());
}

#[test]
fn actor_with_all_slot_kinds_parses() {
    let src = "mod M\n\
        actor UsersApi {\n\
        \x20 const path = \"/api/users/*\"\n\
        \x20 uses { Db <- PostgresDb }\n\
        \x20 state { hits: Int = 0 }\n\
        \x20 spawn() -> Unit {}\n\
        \x20 receive<Msg>(msg) { handle(msg) }\n\
        \x20 http(path: String, req: Request) -> Response effect Db { respond() }\n\
        \x20 despawn() -> Unit {}\n\
        \x20 fn respond() -> Response { ok() }\n\
        \x20 test { spawn() {} }\n\
        }\n";
    let out = parse_str(src);
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let actor = find_first(&out.tree, SyntaxKind::ActorDecl).expect("ActorDecl");
    assert!(find_first(actor, SyntaxKind::ActorConst).is_some());
    assert!(find_first(actor, SyntaxKind::UsesBlock).is_some());
    assert!(find_first(actor, SyntaxKind::StateBlock).is_some());
    assert!(find_first(actor, SyntaxKind::SpawnSlot).is_some());
    assert!(find_first(actor, SyntaxKind::ReceiveSlot).is_some());
    assert!(find_first(actor, SyntaxKind::HttpSlot).is_some());
    assert!(find_first(actor, SyntaxKind::DespawnSlot).is_some());
    assert!(find_first(actor, SyntaxKind::FnDecl).is_some());
    assert!(find_first(actor, SyntaxKind::TestBlock).is_some());
}

#[test]
fn uses_block_binds_effect_to_path_provider() {
    let out = parse_str(
        "mod M\nactor A {\n  uses {\n    Log  <- StdoutLog\n    File <- Providers::PosixFile\n  }\n}\n",
    );
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let uses = find_first(&out.tree, SyntaxKind::UsesBlock).expect("UsesBlock");
    let bindings = uses
        .children
        .iter()
        .filter(
            |c| matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::UsesBinding),
        )
        .count();
    assert_eq!(bindings, 2);
}

#[test]
fn actor_const_has_no_type_annotation_or_semicolon() {
    // The actor-root const differs from the module `const N: T = E;`.
    let out = parse_str("mod M\nactor W {\n  const lifetime = Bound\n}\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let c = find_first(&out.tree, SyntaxKind::ActorConst).expect("ActorConst");
    // No TypeExpr child (untyped) and the value is a plain path expression.
    assert!(find_first(c, SyntaxKind::TypeExpr).is_none());
    assert!(find_first(c, SyntaxKind::PathExpr).is_some());
}

#[test]
fn receive_wildcard_binder_parses() {
    let out = parse_str("mod M\nactor A {\n  receive<Shutdown>(_) { stop() }\n}\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let recv = find_first(&out.tree, SyntaxKind::ReceiveSlot).expect("ReceiveSlot");
    assert!(find_first(recv, SyntaxKind::GenericArgs).is_some());
    assert!(find_first(recv, SyntaxKind::WildcardPattern).is_some());
}

#[test]
fn multiple_receive_blocks_parse() {
    let out = parse_str(
        "mod M\nactor A {\n  receive<Inc>(m) { go() }\n  receive<Stop>(_) { stop() }\n}\n",
    );
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let actor = find_first(&out.tree, SyntaxKind::ActorDecl).expect("ActorDecl");
    let recvs = actor
        .children
        .iter()
        .filter(
            |c| matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::ReceiveSlot),
        )
        .count();
    assert_eq!(recvs, 2);
}

#[test]
fn actor_test_block_mirrors_actor_slots() {
    // The slice-27 test block, extended by slice 29 to accept actor slots.
    let out = parse_str(
        "mod M\nactor Counter {\n  test {\n    state { count: Int = 0 }\n    spawn(initial: Int) { go() }\n    receive<Msg>(msg) { go() }\n    despawn() {}\n    seed fn current() -> Int { count }\n  }\n}\n",
    );
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let tb = find_first(&out.tree, SyntaxKind::TestBlock).expect("TestBlock");
    assert!(find_first(tb, SyntaxKind::SpawnSlot).is_some());
    assert!(find_first(tb, SyntaxKind::ReceiveSlot).is_some());
    assert!(find_first(tb, SyntaxKind::DespawnSlot).is_some());
    assert!(find_first(tb, SyntaxKind::SeedFn).is_some());
}

// -- Recovery ---------------------------------------------------------

#[test]
fn actor_missing_name_emits_e0102() {
    let out = parse_str("mod M\nactor {}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0102"), "codes={codes:?}");
}

#[test]
fn actor_missing_open_brace_emits_e0103_and_recovers() {
    let out = parse_str("mod M\nactor Worker\nrecord Bar { y: Int }\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0103"), "codes={codes:?}");
    assert!(find_first(&out.tree, SyntaxKind::RecordDecl).is_some());
}

#[test]
fn actor_unterminated_body_emits_e0104() {
    let out = parse_str("mod M\nactor W {\n  spawn() {}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0104"), "codes={codes:?}");
}

#[test]
fn actor_stray_member_emits_e0105_and_recovers() {
    let out = parse_str("mod M\nactor W {\n  42\n  spawn() {}\n}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0105"), "codes={codes:?}");
    // Recovery: the slot after the stray token still surfaces.
    assert!(find_first(&out.tree, SyntaxKind::SpawnSlot).is_some());
}

#[test]
fn uses_missing_open_brace_emits_e0106() {
    let out = parse_str("mod M\nactor W {\n  uses Log\n}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0106"), "codes={codes:?}");
}

#[test]
fn uses_stray_token_emits_e0108_and_recovers() {
    let out = parse_str("mod M\nactor W {\n  uses { 42 Log <- StdoutLog }\n}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0108"), "codes={codes:?}");
    assert!(find_first(&out.tree, SyntaxKind::UsesBinding).is_some());
}

#[test]
fn uses_binding_missing_arrow_emits_e0109() {
    let out = parse_str("mod M\nactor W {\n  uses { Log StdoutLog }\n}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0109"), "codes={codes:?}");
}

#[test]
fn receive_missing_generics_emits_e0110() {
    let out = parse_str("mod M\nactor W {\n  receive(msg) { go() }\n}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0110"), "codes={codes:?}");
}

#[test]
fn receive_missing_open_paren_emits_e0111() {
    let out = parse_str("mod M\nactor W {\n  receive<Msg> msg) { go() }\n}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0111"), "codes={codes:?}");
}

#[test]
fn actor_const_missing_eq_emits_e0115() {
    let out = parse_str("mod M\nactor W {\n  const lifetime Bound\n}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0115"), "codes={codes:?}");
}

#[test]
fn slot_missing_body_brace_emits_e0114() {
    let out = parse_str("mod M\nactor W {\n  spawn() -> Unit\n}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0114"), "codes={codes:?}");
}

// -- Lossless CST -----------------------------------------------------

#[test]
fn actor_tree_is_byte_complete() {
    let src = "mod M\nactor Counter {\n  const supervise = Permanent\n  uses { Log <- StdoutLog }\n  state { count: Int = 0 }\n  spawn(initial: Int) -> Unit effect Log { go() }\n  receive<Msg>(msg) { go() }\n  despawn() -> Unit {}\n  test { spawn() {} }\n}\n";
    let out = parse_str(src);
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    assert_eq!(covered_bytes(&out.tree), src.len());
}
