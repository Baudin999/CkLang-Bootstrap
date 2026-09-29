//! Unit tests for the parser, split by production so that no single
//! file exceeds the architectural R3 line cap (850).
//!
//! Module layout mirrors `src/`: each per-production module lives in
//! its own file under `tests/`, and shared helpers + cross-cutting
//! tests (module-header recovery, top-level dispatch, round-trip)
//! live in this `mod.rs`. Children of `tests` access the shared
//! helpers and crate items via `use super::*` plus a per-child
//! `use ck_lex::SyntaxKind` line; that keeps the import surface in
//! each test file under three lines.

use super::*;
use ck_lex::lex;

mod actor_decl;
mod block;
mod config_block;
mod const_decl;
mod data_decl;
mod effect_decl;
mod expr;
mod fn_decl;
mod if_expr;
mod impl_decl;
mod index_expr;
mod lambda;
mod list_expr;
mod match_expr;
mod operator;
mod pattern;
mod provides_clause;
mod range_expr;
mod record_expr;
mod stmt;
mod stmt_keywords;
mod test_decl;
mod trait_decl;
mod tuple;
mod turbofish;
mod type_decl;
mod union_type;
mod while_stmt;
mod with_expr;

pub(super) fn parse_str(src: &str) -> ParseOutput {
    parse(FileId(0), lex(FileId(0), src))
}

pub(super) fn find_first(node: &SyntaxNode, kind: SyntaxKind) -> Option<&SyntaxNode> {
    for child in &node.children {
        if let ck_syntax::SyntaxChild::Node(n) = child {
            if n.kind == kind {
                return Some(n);
            }
            if let Some(found) = find_first(n, kind) {
                return Some(found);
            }
        }
    }
    None
}

pub(super) fn covered_bytes(node: &SyntaxNode) -> usize {
    let mut total = 0usize;
    for child in &node.children {
        match child {
            ck_syntax::SyntaxChild::Node(n) => total += covered_bytes(n),
            ck_syntax::SyntaxChild::Token(t) => {
                total += t.span.end.to_usize() - t.span.start.to_usize();
            }
        }
    }
    total
}

// -- Module header / top-level dispatch -------------------------------

#[test]
fn empty_file_emits_e0009() {
    let out = parse_str("");
    assert_eq!(out.tree.kind, SyntaxKind::SourceFile);
    assert_eq!(out.diagnostics.len(), 1);
    assert_eq!(out.diagnostics[0].code, "E0009");
}

#[test]
fn happy_path_mod_header() {
    let out = parse_str("mod Foo\n");
    assert!(out.diagnostics.is_empty());
    let header = out
        .tree
        .children
        .iter()
        .find_map(|c| match c {
            ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::ModuleHeader => Some(n),
            _ => None,
        })
        .expect("ModuleHeader child");
    assert_eq!(header.span.start, BytePos(0));
    assert_eq!(header.span.end, BytePos(7));
}

#[test]
fn mod_without_name_emits_e0010() {
    let out = parse_str("mod\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert_eq!(codes, vec!["E0010"]);
}

#[test]
fn non_mod_first_token_emits_e0009() {
    let out = parse_str("fn foo\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert_eq!(codes, vec!["E0009"]);
}

#[test]
fn lexer_diagnostics_pass_through() {
    // `1e10` is E0008 from the lexer (exponent notation is not in v0);
    // the parser still runs and emits E0009 because the file doesn't
    // start with `mod`. Both codes must surface together.
    let out = parse_str("1e10\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0008"));
    assert!(codes.contains(&"E0009"));
}

#[test]
fn leading_trivia_does_not_block_mod_recognition() {
    let out = parse_str("// banner\n\nmod Bar\n");
    assert!(out.diagnostics.is_empty());
}

#[test]
fn tree_is_byte_complete() {
    let src = "mod Foo\n";
    let out = parse_str(src);
    let covered = covered_bytes(&out.tree);
    assert_eq!(covered, src.len());
}

#[test]
fn actor_decl_and_following_record_both_parse() {
    // Slice 29 retired the last placeholder: `actor` is now a real
    // declaration (no E0012), and the following `record` still parses —
    // the cross-production top-level recovery that the old placeholder
    // test guarded is preserved.
    let out = parse_str("mod M\nactor Worker {}\nrecord Bar { y: Int }\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    assert!(find_first(&out.tree, SyntaxKind::ActorDecl).is_some());
    let recs: Vec<_> = out
        .tree
        .children
        .iter()
        .filter_map(|c| match c {
            ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::RecordDecl => Some(n),
            _ => None,
        })
        .collect();
    assert_eq!(recs.len(), 1);
}

#[test]
fn top_level_unexpected_token_emits_e0013_and_recovers() {
    let out = parse_str("mod M\n42\nrecord Bar { y: Int }\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0013"), "codes={codes:?}");
    assert!(find_first(&out.tree, SyntaxKind::RecordDecl).is_some());
}

// -- Record declaration -----------------------------------------------

#[test]
fn record_simple_parses_cleanly() {
    let out = parse_str("mod M\nrecord Point { x: Int, y: Int }\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let rec = find_first(&out.tree, SyntaxKind::RecordDecl).expect("RecordDecl");
    let fields: Vec<_> = rec
        .children
        .iter()
        .filter_map(|c| match c {
            ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::RecordField => Some(n),
            _ => None,
        })
        .collect();
    assert_eq!(fields.len(), 2);
}

#[test]
fn record_with_generics_and_composes_clause_parses() {
    let out =
        parse_str("mod M\nrecord Pair<A, B> composes Show, Equals { first: A, second: B, }\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let rec = find_first(&out.tree, SyntaxKind::RecordDecl).expect("RecordDecl");
    assert!(find_first(rec, SyntaxKind::GenericParams).is_some());
    assert!(find_first(rec, SyntaxKind::ComposesClause).is_some());
}

#[test]
fn record_field_with_path_and_generic_args() {
    let out = parse_str("mod M\nrecord U { friends: List<Net::Host>, }\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let rec = find_first(&out.tree, SyntaxKind::RecordDecl).expect("RecordDecl");
    let field = find_first(rec, SyntaxKind::RecordField).expect("RecordField");
    let ty = find_first(field, SyntaxKind::TypeExpr).expect("TypeExpr");
    assert!(find_first(ty, SyntaxKind::GenericArgs).is_some());
}

#[test]
fn record_missing_name_emits_e0014() {
    let out = parse_str("mod M\nrecord { x: Int }\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0014"), "codes={codes:?}");
}

#[test]
fn record_missing_open_brace_emits_e0015() {
    let out = parse_str("mod M\nrecord Foo\nrecord Bar { y: Int }\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0015"), "codes={codes:?}");
    // Recovery: the second record decl should still parse cleanly.
    let recs: Vec<_> = out
        .tree
        .children
        .iter()
        .filter_map(|c| match c {
            ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::RecordDecl => Some(n),
            _ => None,
        })
        .collect();
    assert_eq!(recs.len(), 2);
}

#[test]
fn record_unterminated_body_emits_e0016() {
    let out = parse_str("mod M\nrecord Foo { x: Int\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0016"), "codes={codes:?}");
}

#[test]
fn record_field_missing_colon_emits_e0018() {
    let out = parse_str("mod M\nrecord Foo { x Int }\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0018"), "codes={codes:?}");
}

#[test]
fn record_tree_is_byte_complete() {
    let src = "mod M\nrecord Pair<A, B> composes Show { first: A, second: B }\n";
    let out = parse_str(src);
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let covered = covered_bytes(&out.tree);
    assert_eq!(covered, src.len());
}

// -- Cross-production round-trip --------------------------------------

#[test]
fn parsed_cst_round_trips_to_input() {
    // The lossless-CST contract: walking the parser's tree and
    // concatenating every token's source slice must equal the input
    // bytes. Sources cover happy paths, error-recovery paths, and
    // each major production a parser slice has introduced so far.
    for src in [
        "mod Foo\n",
        "  // leading\nmod Bar\n",
        "mod Foo\nrecord R { x: Int, y: Int }\n",
        "mod Foo\nrecord R<T> { x: T }\n",
        "mod Foo\nfn noop() {}\n",
        "mod Foo\nfn save(line: String) -> Unit effect File {\n  body\n}\n",
        "mod Foo\nconst MAX: Int = 4 * 1024;\n",
        "mod Foo\neffect File {\n  fn read(p: Path) -> Bytes\n  fn exists(p: Path) -> Bool\n}\n",
        "mod Foo\ntrait Show<T> {\n  fn show(t: T) -> String\n}\n",
        "mod Foo\ntrait Iter<It, Item> {\n  fn next(it: It) -> Option<Item>\n  fn empty() -> It\n}\n",
        "mod Foo\nimpl Show<Point> {\n  fn show(p: Point) -> String { x }\n}\n",
        "mod Foo\nimpl Iter<MyIter, u32> {\n  fn next(it: MyIter) -> Option<u32> { None }\n  fn empty() -> MyIter { x }\n}\n",
        "mod Foo\nactor W {\n  const lifetime = Bound\n  spawn() -> Unit { go() }\n  receive<Msg>(m) { go() }\n  despawn() -> Unit {}\n  test { spawn() {} }\n}\n",
        // Stage G: the general `= expr` body, and the `(| … |)` tuple type +
        // labeled literal — every token (labels, `(|` / `|)`) must round-trip.
        "mod Foo\nfn arena_over(r: Region) -> Arena = Arena(r, 0)\n",
        "mod Foo\nnewtype Geo = (| lat: f64, lon: f64 |)\n",
        "mod Foo\nfn alloc(a: Arena) -> (| handle: Handle, arena: Arena |) = (| handle: h, arena: a |)\n",
        // missing-mod-header recovery wraps the whole file in Error,
        // but the tokens themselves must still cover every byte.
        "fn x = 3.14\n",
        // unterminated string emits E0003 + Error token; round-trip
        // must still hold because the Error token spans the bad run.
        "mod Foo\nlet s = \"oops\nx\n",
    ] {
        let out = parse_str(src);
        let rendered = ck_syntax::cst_to_source(&out.tree, src);
        assert_eq!(
            rendered, src,
            "CST round-trip failed for source {src:?}\n  rendered: {rendered:?}",
        );
    }
}
