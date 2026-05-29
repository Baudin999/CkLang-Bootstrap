//! Unit tests for the typed AST accessors. Kept in a sibling module so
//! `ast.rs` stays under architectural rule R3's file line-count cap.

use super::*;
use crate::SyntaxBuilder;
use ck_lex::Token;
use ck_span::{BytePos, FileId};

fn tok(kind: SyntaxKind, start: u32, end: u32) -> Token {
    Token {
        kind,
        span: Span::new(FileId(0), BytePos(start), BytePos(end)),
    }
}

/// Build `<decl_kind> <keyword> Name` with the name nested behind a child
/// node first, to prove `name()` ignores nested idents and picks the
/// first *direct* `Ident` token. Mirrors the real CST shape for e.g.
/// `fn id<T>(...)` where `T` is an `Ident` inside a `GenericParams` node.
fn fn_decl_with_generics() -> SyntaxNode {
    // fn id <T> — id is the direct name, T is nested in GenericParams.
    let mut b = SyntaxBuilder::new(FileId(0));
    b.start_node(SyntaxKind::SourceFile);
    b.start_node(SyntaxKind::FnDecl);
    b.token(tok(SyntaxKind::Fn, 0, 2));
    b.token(tok(SyntaxKind::Ident, 3, 5)); // "id" — the name
    b.start_node(SyntaxKind::GenericParams);
    b.token(tok(SyntaxKind::LAngle, 5, 6));
    b.token(tok(SyntaxKind::Ident, 6, 7)); // "T" — nested, NOT the name
    b.token(tok(SyntaxKind::RAngle, 7, 8));
    b.finish_node();
    b.finish_node();
    b.finish_root()
}

fn first_decl(root: &SyntaxNode) -> &SyntaxNode {
    let SyntaxChild::Node(n) = &root.children[0] else {
        panic!("expected a node child");
    };
    n
}

#[test]
fn fn_name_is_first_direct_ident_not_nested_generic() {
    let root = fn_decl_with_generics();
    let decl = DeclHead::from_node(first_decl(&root)).expect("FnDecl");
    let name = decl.name().expect("has a name");
    // The name span is "id" [3..5], not the generic "T" [6..7].
    assert_eq!(name.span, Span::new(FileId(0), BytePos(3), BytePos(5)));
    let src = "fn id<T>";
    assert_eq!(name.text(src), "id");
}

#[test]
fn from_node_classifies_each_decl_kind() {
    for (kind, ctor_kw) in [
        (SyntaxKind::RecordDecl, SyntaxKind::Record),
        (SyntaxKind::DataDecl, SyntaxKind::Data),
        (SyntaxKind::ConstDecl, SyntaxKind::Const),
    ] {
        let mut b = SyntaxBuilder::new(FileId(0));
        b.start_node(SyntaxKind::SourceFile);
        b.start_node(kind);
        b.token(tok(ctor_kw, 0, 1));
        b.token(tok(SyntaxKind::Ident, 2, 5));
        b.finish_node();
        let root = b.finish_root();
        let decl = DeclHead::from_node(first_decl(&root)).expect("a decl head");
        assert!(decl.name().is_some(), "{kind:?} should resolve a name");
    }
}

#[test]
fn non_decl_node_is_not_a_decl_head() {
    let mut b = SyntaxBuilder::new(FileId(0));
    b.start_node(SyntaxKind::SourceFile);
    b.start_node(SyntaxKind::ModuleHeader);
    b.token(tok(SyntaxKind::Mod, 0, 3));
    b.token(tok(SyntaxKind::Ident, 4, 7));
    b.finish_node();
    let root = b.finish_root();
    let header_node = first_decl(&root);
    assert!(DeclHead::from_node(header_node).is_none());
    // ...but it IS a module header, with a readable name.
    let hdr = ModuleHeader::from_node(header_node).expect("ModuleHeader");
    assert_eq!(hdr.name().expect("name").text("mod Foo"), "Foo");
}

/// Build `effect Log { fn info(...) fn warn(...) }` with the effect name
/// as a direct token and two `EffectOp` child nodes, to prove `name()`
/// reads the effect name and `operations()` yields each op's name.
fn effect_decl_with_two_ops() -> SyntaxNode {
    let mut b = SyntaxBuilder::new(FileId(0));
    b.start_node(SyntaxKind::SourceFile);
    b.start_node(SyntaxKind::EffectDecl);
    b.token(tok(SyntaxKind::Effect, 0, 6));
    b.token(tok(SyntaxKind::Ident, 7, 10)); // "Log" — the effect name
    b.start_node(SyntaxKind::EffectOp);
    b.token(tok(SyntaxKind::Fn, 13, 15));
    b.token(tok(SyntaxKind::Ident, 16, 20)); // "info"
    b.finish_node();
    b.start_node(SyntaxKind::EffectOp);
    b.token(tok(SyntaxKind::Fn, 21, 23));
    b.token(tok(SyntaxKind::Ident, 24, 28)); // "warn"
    b.finish_node();
    b.finish_node();
    b.finish_root()
}

#[test]
fn effect_decl_reads_name_and_operation_names() {
    let src = "effect Log { fn info fn warn }";
    let root = effect_decl_with_two_ops();
    let node = first_decl(&root);
    let eff = EffectDecl::from_node(node).expect("EffectDecl");
    assert_eq!(eff.name().expect("effect name").text(src), "Log");
    let ops: Vec<&str> = eff
        .operations()
        .map(|op| op.name().expect("op name").text(src))
        .collect();
    assert_eq!(ops, ["info", "warn"], "operations() yields ops in order");
}

#[test]
fn effect_decl_from_non_effect_node_is_none() {
    let root = fn_decl_with_generics();
    assert!(EffectDecl::from_node(first_decl(&root)).is_none());
}

#[test]
fn malformed_decl_without_name_returns_none() {
    // `fn` with no following identifier — the parser's error-recovery
    // shape. name() must be None so the resolver skips it.
    let mut b = SyntaxBuilder::new(FileId(0));
    b.start_node(SyntaxKind::SourceFile);
    b.start_node(SyntaxKind::FnDecl);
    b.token(tok(SyntaxKind::Fn, 0, 2));
    b.start_node(SyntaxKind::Error);
    b.finish_node();
    b.finish_node();
    let root = b.finish_root();
    let decl = DeclHead::from_node(first_decl(&root)).expect("FnDecl");
    assert!(decl.name().is_none());
}

/// Build `trait Identified { id: u64 }` — a field-only trait body whose lone
/// field is the shared `RecordField` node (Ident name + `TypeExpr` type).
fn trait_with_one_field() -> SyntaxNode {
    let mut b = SyntaxBuilder::new(FileId(0));
    b.start_node(SyntaxKind::SourceFile);
    b.start_node(SyntaxKind::TraitDecl);
    b.token(tok(SyntaxKind::Trait, 0, 5));
    b.token(tok(SyntaxKind::Ident, 6, 16)); // "Identified" — the trait name
    b.start_node(SyntaxKind::RecordField);
    b.token(tok(SyntaxKind::Ident, 19, 21)); // "id" — the field name
    b.token(tok(SyntaxKind::Colon, 21, 22));
    b.start_node(SyntaxKind::TypeExpr);
    b.start_node(SyntaxKind::TypePath);
    b.token(tok(SyntaxKind::Ident, 23, 26)); // "u64"
    b.finish_node();
    b.finish_node();
    b.finish_node(); // RecordField
    b.finish_node(); // TraitDecl
    b.finish_root()
}

#[test]
fn trait_decl_projects_its_body_fields() {
    let root = trait_with_one_field();
    let DeclHead::Trait(t) = DeclHead::from_node(first_decl(&root)).expect("TraitDecl") else {
        panic!("expected a TraitDecl");
    };
    // The trait name is the first direct Ident, not the field name.
    let src = "trait Identified { id: u64 }";
    assert_eq!(t.name().expect("name").text(src), "Identified");
    // fields() yields the one body field, with its name and type readable
    // through the shared RecordField projection.
    let fields: Vec<_> = t.fields().collect();
    assert_eq!(fields.len(), 1);
    assert_eq!(fields[0].name().expect("field name").text(src), "id");
    assert!(fields[0].ty().is_some(), "field type projects");
}

/// Build `record Event composes Timestamped, Collection<T> { name: String }` —
/// a record with a `composes` clause (one bare trait, one generic-args trait)
/// and one body field, exercising both new `RecordDecl` accessors.
fn record_with_composes_and_field() -> SyntaxNode {
    let mut b = SyntaxBuilder::new(FileId(0));
    b.start_node(SyntaxKind::SourceFile);
    b.start_node(SyntaxKind::RecordDecl);
    b.token(tok(SyntaxKind::Record, 0, 6));
    b.token(tok(SyntaxKind::Ident, 7, 12)); // "Event" — the record name
    b.start_node(SyntaxKind::ComposesClause);
    b.token(tok(SyntaxKind::Composes, 13, 21));
    b.token(tok(SyntaxKind::Ident, 22, 33)); // "Timestamped"
    b.token(tok(SyntaxKind::Comma, 33, 34));
    b.token(tok(SyntaxKind::Ident, 35, 45)); // "Collection"
    b.start_node(SyntaxKind::GenericArgs);
    b.token(tok(SyntaxKind::LAngle, 45, 46));
    b.token(tok(SyntaxKind::Ident, 46, 47)); // "T" — NOT a composed-trait name
    b.token(tok(SyntaxKind::RAngle, 47, 48));
    b.finish_node(); // GenericArgs
    b.finish_node(); // ComposesClause
    b.start_node(SyntaxKind::RecordField);
    b.token(tok(SyntaxKind::Ident, 51, 55)); // "name" — the field name
    b.token(tok(SyntaxKind::Colon, 55, 56));
    b.start_node(SyntaxKind::TypeExpr);
    b.start_node(SyntaxKind::TypePath);
    b.token(tok(SyntaxKind::Ident, 57, 63)); // "String"
    b.finish_node();
    b.finish_node();
    b.finish_node(); // RecordField
    b.finish_node(); // RecordDecl
    b.finish_root()
}

#[test]
fn record_decl_projects_body_fields_and_composed_traits() {
    let src = "record Event composes Timestamped, Collection<T> { name: String }";
    let root = record_with_composes_and_field();
    let DeclHead::Record(r) = DeclHead::from_node(first_decl(&root)).expect("RecordDecl") else {
        panic!("expected a RecordDecl");
    };
    // fields() yields the one body field via the shared RecordField node.
    let fields: Vec<_> = r.fields().collect();
    assert_eq!(fields.len(), 1);
    assert_eq!(fields[0].name().expect("field name").text(src), "name");
    assert!(fields[0].ty().is_some(), "field type projects");
    // composed_traits() yields only the trait *head* names — the generic arg
    // `T` of `Collection<T>` is nested and must not surface.
    let composed: Vec<_> = r
        .composed_traits()
        .map(|t| t.text(src).to_owned())
        .collect();
    assert_eq!(composed, ["Timestamped", "Collection"]);
}

/// Build `r.f` — a `MemberExpr` wrapping a `PathExpr` receiver and a field
/// `Ident` token after the `.`.
fn member_access_expr() -> SyntaxNode {
    let mut b = SyntaxBuilder::new(FileId(0));
    b.start_node(SyntaxKind::SourceFile);
    b.start_node(SyntaxKind::MemberExpr);
    b.start_node(SyntaxKind::PathExpr);
    b.token(tok(SyntaxKind::Ident, 0, 1)); // "r" — the receiver
    b.finish_node();
    b.token(tok(SyntaxKind::Dot, 1, 2));
    b.token(tok(SyntaxKind::Ident, 2, 3)); // "f" — the field name
    b.finish_node(); // MemberExpr
    b.finish_root()
}

#[test]
fn member_expr_projects_receiver_and_field_name() {
    let src = "r.f";
    let root = member_access_expr();
    let member = MemberExpr::from_node(first_decl(&root)).expect("MemberExpr");
    // The receiver is the child node (the `PathExpr` for `r`), not a token.
    assert_eq!(
        member.receiver().expect("receiver").kind,
        SyntaxKind::PathExpr
    );
    // The field name is the direct Ident token after the `.` — `f`, not `r`
    // (which is nested inside the receiver node).
    assert_eq!(member.field_name().expect("field name").text(src), "f");
}
