//! `ProvidesClause` production tests (slice 28).
//!
//! `mod Name provides Effect` is a *header clause*, not a nested block:
//! the file is the provider, and the operation implementations are the
//! file's ordinary top-level `FnDecl`s. These tests assert the clause
//! hangs off `ModuleHeader`, that it is optional (a plain `mod Name`
//! header is unchanged), that it accepts a generic marker effect, and
//! that a missing effect name recovers cleanly into the item loop.

use super::*;
use ck_lex::SyntaxKind;

fn module_header(out: &ParseOutput) -> &SyntaxNode {
    out.tree
        .children
        .iter()
        .find_map(|c| match c {
            ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::ModuleHeader => Some(n),
            _ => None,
        })
        .expect("ModuleHeader child")
}

#[test]
fn provider_header_parses_cleanly() {
    let out = parse_str("mod PosixFile provides File\nfn read(p: Path) -> Bytes {}\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let header = module_header(&out);
    let clause = find_first(header, SyntaxKind::ProvidesClause).expect("ProvidesClause");
    // The effect reference is a bare `TypePath` (`File`), no generic args.
    assert!(find_first(clause, SyntaxKind::TypePath).is_some());
    assert!(find_first(clause, SyntaxKind::GenericArgs).is_none());
    // The provider's operations are ordinary top-level functions, not
    // nested inside the header.
    assert!(find_first(&out.tree, SyntaxKind::FnDecl).is_some());
}

#[test]
fn plain_header_has_no_provides_clause() {
    // The clause is optional: a regular module header is untouched by
    // slice 28 (regression guard).
    let out = parse_str("mod Parser\nfn split() -> Unit {}\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let header = module_header(&out);
    assert!(find_first(header, SyntaxKind::ProvidesClause).is_none());
}

#[test]
fn provider_header_generic_marker_effect_parses() {
    // A marker effect (`Alloc<Ctx>`) carries generic args; the clause
    // reuses the shared `GenericArgs` production.
    let out = parse_str("mod ArenaAlloc provides Alloc<Ctx>\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let clause =
        find_first(module_header(&out), SyntaxKind::ProvidesClause).expect("ProvidesClause");
    assert!(find_first(clause, SyntaxKind::GenericArgs).is_some());
}

#[test]
fn provides_missing_effect_name_emits_e0101_and_recovers() {
    // `provides` with no effect name → E0101 at the cursor; the clause
    // closes and the following top-level declaration still parses.
    let out = parse_str("mod Foo provides\nrecord R { x: Int }\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0101"), "codes={codes:?}");
    assert!(find_first(&out.tree, SyntaxKind::RecordDecl).is_some());
}

#[test]
fn stray_mod_in_item_loop_emits_e0013() {
    // After slice 28, a `mod` token is only ever the file header. A second
    // `mod` mid-file is not a nested module (v1 has none) — it is an
    // unexpected top-level token, and the following decl still recovers.
    let out = parse_str("mod Foo\nmod Bar\nrecord R { x: Int }\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0013"), "codes={codes:?}");
    assert!(
        !codes.contains(&"E0012"),
        "a stray `mod` should be E0013, not the placeholder E0012: {codes:?}"
    );
    assert!(find_first(&out.tree, SyntaxKind::RecordDecl).is_some());
}

#[test]
fn provider_header_is_byte_complete() {
    let src = "mod PosixFile provides File\nfn read(p: Path) -> Bytes {}\n";
    let out = parse_str(src);
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    assert_eq!(covered_bytes(&out.tree), src.len());
}
