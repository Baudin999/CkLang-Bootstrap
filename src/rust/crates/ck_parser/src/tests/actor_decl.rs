//! `ActorDecl` and its slot productions (slice 29 / actor phase). `spawn` and
//! `receive` keep keyword slot nodes (each accepting an optional leading `fn`);
//! `despawn` / `http` are de-keyworded `FnDecl`s recognized by name.

use super::*;
use ck_lex::SyntaxKind;
use ck_syntax::ActorDecl;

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
    // The uniform `fn` surface across all four slot kinds.
    let src = "mod M\n\
        actor UsersApi {\n\
        \x20 const path = \"/api/users/*\"\n\
        \x20 let mut hits: Int = 0;\n\
        \x20 fn spawn() -> Unit {}\n\
        \x20 fn receive<Msg>(msg) { handle(msg) }\n\
        \x20 fn http(path: String, req: Request) -> Response effect Db { respond() }\n\
        \x20 fn despawn() -> Unit {}\n\
        \x20 fn respond() -> Response { ok() }\n\
        \x20 test { fn spawn() {} }\n\
        }\n";
    let out = parse_str(src);
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let actor_node = find_first(&out.tree, SyntaxKind::ActorDecl).expect("ActorDecl");
    assert!(find_first(actor_node, SyntaxKind::ActorConst).is_some());
    assert!(find_first(actor_node, SyntaxKind::LetStmt).is_some());
    assert!(find_first(actor_node, SyntaxKind::ReceiveSlot).is_some());
    assert!(find_first(actor_node, SyntaxKind::FnDecl).is_some());
    assert!(find_first(actor_node, SyntaxKind::TestBlock).is_some());
    let actor = ActorDecl::from_node(actor_node).expect("ActorDecl view");
    assert!(actor.spawn_slots(src).next().is_some(), "spawn slot");
    assert!(actor.despawn_slots(src).next().is_some(), "despawn slot");
    assert!(actor.http_slots(src).next().is_some(), "http slot");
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
fn receive_concurrency_clause_composes_with_the_effect_row() {
    // D2: the mailbox depth is a TAIL CLAUSE after the effect row, not a
    // generic argument — `<…>` carries the dispatch key and nothing else.
    let out = parse_str(
        "mod M\nactor A {\n  fn receive<Inc>(m: Inc) -> Unit effect Log concurrency 12 { go() }\n}\n",
    );
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let recv = find_first(&out.tree, SyntaxKind::ReceiveSlot).expect("ReceiveSlot");
    assert!(find_first(recv, SyntaxKind::EffectClause).is_some());
    let clause =
        find_first(recv, SyntaxKind::ConcurrencyClause).expect("the tail clause is its own node");
    assert!(
        clause
            .children
            .iter()
            .any(|c| matches!(c, ck_syntax::SyntaxChild::Token(t) if t.kind == SyntaxKind::IntLit)),
        "the clause carries the written slot count"
    );
    // The clause is metadata, so the slot still has its body.
    assert!(find_first(recv, SyntaxKind::Block).is_some());
}

#[test]
fn receive_without_a_concurrency_clause_carries_no_node() {
    let out = parse_str("mod M\nactor A {\n  receive<Inc>(m) { go() }\n}\n");
    let recv = find_first(&out.tree, SyntaxKind::ReceiveSlot).expect("ReceiveSlot");
    assert!(
        find_first(recv, SyntaxKind::ConcurrencyClause).is_none(),
        "omitted means the desugar's default, not an empty clause"
    );
}

#[test]
fn concurrency_without_an_integer_count_is_e0113() {
    let out = parse_str("mod M\nactor A {\n  receive<Inc>(m) concurrency n { go() }\n}\n");
    assert!(
        out.diagnostics.iter().any(|d| d.code == "E0113"),
        "the slot count is a written number, never an expression: {:?}",
        out.diagnostics
    );
}

#[test]
fn actor_test_block_mirrors_actor_slots() {
    // The slice-27 test block, extended by slice 29 to accept actor slots.
    let out = parse_str(
        "mod M\nactor Counter {\n  test {\n    state { count: Int = 0 }\n    fn spawn(initial: Int) { go() }\n    fn receive<Msg>(msg) { go() }\n    fn despawn() {}\n    seed fn current() -> Int { count }\n  }\n}\n",
    );
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let tb = find_first(&out.tree, SyntaxKind::TestBlock).expect("TestBlock");
    assert!(find_first(tb, SyntaxKind::ReceiveSlot).is_some());
    assert!(find_first(tb, SyntaxKind::FnDecl).is_some());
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
    let out = parse_str("mod M\nactor W {\n  fn spawn() {}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0104"), "codes={codes:?}");
}

#[test]
fn actor_stray_member_emits_e0105_and_recovers() {
    let out = parse_str("mod M\nactor W {\n  42\n  fn spawn() {}\n}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0105"), "codes={codes:?}");
    // Recovery: the fn-shaped slot after the stray token still surfaces.
    assert!(find_first(&out.tree, SyntaxKind::FnDecl).is_some());
}

#[test]
fn receive_missing_generics_emits_e0106() {
    let out = parse_str("mod M\nactor W {\n  receive(msg) { go() }\n}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0106"), "codes={codes:?}");
}

#[test]
fn receive_missing_open_paren_emits_e0107() {
    let out = parse_str("mod M\nactor W {\n  receive<Msg> msg) { go() }\n}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0107"), "codes={codes:?}");
}

#[test]
fn actor_const_missing_eq_emits_e0111() {
    let out = parse_str("mod M\nactor W {\n  const lifetime Bound\n}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0111"), "codes={codes:?}");
}

#[test]
fn slot_missing_body_brace_emits_e0035() {
    // A fn-shaped slot (`fn spawn`) with no body is an ordinary `FnDecl`
    // missing its body — E0035, the fn-decl code, since `spawn` de-keyworded.
    let out = parse_str("mod M\nactor W {\n  fn spawn() -> Unit\n}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0035"), "codes={codes:?}");
}

// -- Lossless CST -----------------------------------------------------

#[test]
fn actor_tree_is_byte_complete() {
    let src = "mod M\nactor Counter {\n  const supervise = Permanent\n  let mut count: Int = 0;\n  fn spawn(initial: Int) -> Unit effect Log { go() }\n  receive<Msg>(msg) { go() }\n  fn despawn() -> Unit {}\n  test { fn spawn() {} }\n}\n";
    let out = parse_str(src);
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    assert_eq!(covered_bytes(&out.tree), src.len());
}
