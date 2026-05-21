//! Unit tests for the parser. Kept in a sibling module so production
//! `lib.rs` stays browsable (architectural rule R3 caps it at 850 lines).

use super::*;
use ck_lex::lex;

fn parse_str(src: &str) -> ParseOutput {
    parse(FileId(0), lex(FileId(0), src))
}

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
    // SourceFile contains one ModuleHeader child plus trailing trivia.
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
    // Every input byte should be covered by some token (node or
    // trivia) under SourceFile. Verify by walking the tree.
    let src = "mod Foo\n";
    let out = parse_str(src);
    let covered = covered_bytes(&out.tree);
    assert_eq!(covered, src.len());
}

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
fn record_with_generics_and_traits_clause_parses() {
    let out = parse_str("mod M\nrecord Pair<A, B> traits Show, Equals { first: A, second: B, }\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let rec = find_first(&out.tree, SyntaxKind::RecordDecl).expect("RecordDecl");
    assert!(find_first(rec, SyntaxKind::GenericParams).is_some());
    assert!(find_first(rec, SyntaxKind::TraitsClause).is_some());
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
fn placeholder_decl_emits_e0012_and_recovers() {
    // `const` is locked-but-unimplemented in this slice. The placeholder
    // skips the construct and the following `record` still parses.
    let out = parse_str("mod M\nconst X = 42\nrecord Bar { y: Int }\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0012"), "codes={codes:?}");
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

// -- Data declaration --------------------------------------------------

#[test]
fn data_bare_variants_parse_cleanly() {
    let out = parse_str("mod M\ndata Color { Red, Green, Blue }\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let data = find_first(&out.tree, SyntaxKind::DataDecl).expect("DataDecl");
    let variants: Vec<_> = data
        .children
        .iter()
        .filter_map(|c| match c {
            ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::DataVariant => Some(n),
            _ => None,
        })
        .collect();
    assert_eq!(variants.len(), 3);
    // Bare variants have no payload nodes.
    for v in &variants {
        assert!(find_first(v, SyntaxKind::VariantPositional).is_none());
        assert!(find_first(v, SyntaxKind::VariantNamed).is_none());
    }
}

#[test]
fn data_positional_variant_parses() {
    let out = parse_str("mod M\ndata Option<T> { None, Some(T) }\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let data = find_first(&out.tree, SyntaxKind::DataDecl).expect("DataDecl");
    assert!(find_first(data, SyntaxKind::GenericParams).is_some());
    let positional = find_first(data, SyntaxKind::VariantPositional).expect("VariantPositional");
    // The payload contains exactly one TypeExpr (the `T`).
    let type_exprs: usize = positional
        .children
        .iter()
        .filter(|c| matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::TypeExpr))
        .count();
    assert_eq!(type_exprs, 1);
}

#[test]
fn data_named_variant_parses() {
    let out =
        parse_str("mod M\ndata Proto { Malformed, Auth { reason: String, attempts: Int } }\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let data = find_first(&out.tree, SyntaxKind::DataDecl).expect("DataDecl");
    let named = find_first(data, SyntaxKind::VariantNamed).expect("VariantNamed");
    let fields: usize = named
        .children
        .iter()
        .filter(
            |c| matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::RecordField),
        )
        .count();
    assert_eq!(fields, 2);
}

#[test]
fn data_mixed_variant_shapes_in_one_body() {
    let src = "mod M\ndata Proto {\n  Malformed,\n  Invalid(List<String>),\n  Auth { reason: String },\n}\n";
    let out = parse_str(src);
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let data = find_first(&out.tree, SyntaxKind::DataDecl).expect("DataDecl");
    let variants: Vec<_> = data
        .children
        .iter()
        .filter_map(|c| match c {
            ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::DataVariant => Some(n),
            _ => None,
        })
        .collect();
    assert_eq!(variants.len(), 3);
    // First bare, second positional, third named.
    assert!(find_first(variants[0], SyntaxKind::VariantPositional).is_none());
    assert!(find_first(variants[0], SyntaxKind::VariantNamed).is_none());
    assert!(find_first(variants[1], SyntaxKind::VariantPositional).is_some());
    assert!(find_first(variants[2], SyntaxKind::VariantNamed).is_some());
}

#[test]
fn data_missing_name_emits_e0023() {
    let out = parse_str("mod M\ndata { Red }\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0023"), "codes={codes:?}");
}

#[test]
fn data_missing_open_brace_emits_e0024() {
    // Second decl must still parse — the recovery contract.
    let out = parse_str("mod M\ndata Color\ndata Other { A }\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0024"), "codes={codes:?}");
    let datas: Vec<_> = out
        .tree
        .children
        .iter()
        .filter_map(|c| match c {
            ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::DataDecl => Some(n),
            _ => None,
        })
        .collect();
    assert_eq!(datas.len(), 2);
}

#[test]
fn data_unterminated_body_emits_e0025() {
    let out = parse_str("mod M\ndata Color { Red, Green\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0025"), "codes={codes:?}");
}

#[test]
fn data_stray_token_in_body_emits_e0026() {
    let out = parse_str("mod M\ndata Color { 42, Red }\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0026"), "codes={codes:?}");
    // Recovery: the trailing `Red` variant still surfaces.
    let data = find_first(&out.tree, SyntaxKind::DataDecl).expect("DataDecl");
    let variants: usize = data
        .children
        .iter()
        .filter(
            |c| matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::DataVariant),
        )
        .count();
    assert!(
        variants >= 1,
        "expected at least one DataVariant after recovery"
    );
}

#[test]
fn data_positional_missing_close_paren_emits_e0027() {
    let out = parse_str("mod M\ndata Option<T> { Some(T }\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0027"), "codes={codes:?}");
}

#[test]
fn data_tree_is_byte_complete() {
    let src = "mod M\ndata Proto {\n  Malformed,\n  Invalid(List<String>),\n  Auth { reason: String, attempts: Int },\n}\n";
    let out = parse_str(src);
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let covered = covered_bytes(&out.tree);
    assert_eq!(covered, src.len());
}

#[test]
fn record_tree_is_byte_complete() {
    let src = "mod M\nrecord Pair<A, B> traits Show { first: A, second: B }\n";
    let out = parse_str(src);
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let covered = covered_bytes(&out.tree);
    assert_eq!(covered, src.len());
}

// -- Fn declaration ----------------------------------------------------

#[test]
fn fn_zero_args_parses_cleanly() {
    let out = parse_str("mod M\nfn noop() {}\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let f = find_first(&out.tree, SyntaxKind::FnDecl).expect("FnDecl");
    let params = find_first(f, SyntaxKind::ParamList).expect("ParamList");
    let p: usize = params
        .children
        .iter()
        .filter(|c| matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::Param))
        .count();
    assert_eq!(p, 0);
    assert!(find_first(f, SyntaxKind::Block).is_some());
    assert!(find_first(f, SyntaxKind::ReturnType).is_none());
    assert!(find_first(f, SyntaxKind::EffectClause).is_none());
}

#[test]
fn fn_with_params_parses() {
    let out = parse_str("mod M\nfn add(x: Int, y: Int) {}\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let f = find_first(&out.tree, SyntaxKind::FnDecl).expect("FnDecl");
    let plist = find_first(f, SyntaxKind::ParamList).expect("ParamList");
    let params: Vec<_> = plist
        .children
        .iter()
        .filter_map(|c| match c {
            ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::Param => Some(n),
            _ => None,
        })
        .collect();
    assert_eq!(params.len(), 2);
    for p in &params {
        assert!(find_first(p, SyntaxKind::TypeExpr).is_some());
    }
}

#[test]
fn fn_with_generics_and_return_parses() {
    let out = parse_str("mod M\nfn id<T>(x: T) -> T {}\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let f = find_first(&out.tree, SyntaxKind::FnDecl).expect("FnDecl");
    assert!(find_first(f, SyntaxKind::GenericParams).is_some());
    let ret = find_first(f, SyntaxKind::ReturnType).expect("ReturnType");
    assert!(find_first(ret, SyntaxKind::TypeExpr).is_some());
}

#[test]
fn fn_with_effect_clause_parses() {
    let out = parse_str("mod M\nfn save(line: String) -> Unit effect File, Time {}\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let f = find_first(&out.tree, SyntaxKind::FnDecl).expect("FnDecl");
    let eff = find_first(f, SyntaxKind::EffectClause).expect("EffectClause");
    // Two effect names, comma-separated. We assert via the underlying
    // Ident token count under EffectClause.
    let idents: usize = eff
        .children
        .iter()
        .filter(|c| matches!(c, ck_syntax::SyntaxChild::Token(t) if t.kind == SyntaxKind::Ident))
        .count();
    assert_eq!(idents, 2);
}

#[test]
fn fn_body_balances_nested_braces() {
    // The slice-7 placeholder body must brace-balance: an inner block
    // (or struct-literal-like brace pair) belongs to the body, and the
    // outer `}` closes the function, not the inner one. The next `fn`
    // must still parse cleanly.
    let out = parse_str("mod M\nfn a() { { 1 } }\nfn b() {}\n");
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let fns: Vec<_> = out
        .tree
        .children
        .iter()
        .filter_map(|c| match c {
            ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::FnDecl => Some(n),
            _ => None,
        })
        .collect();
    assert_eq!(fns.len(), 2);
}

#[test]
fn fn_missing_name_emits_e0029() {
    let out = parse_str("mod M\nfn () {}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0029"), "codes={codes:?}");
}

#[test]
fn fn_missing_open_paren_emits_e0030() {
    // Recovery: a following `fn` decl must still parse.
    let out = parse_str("mod M\nfn foo\nfn bar() {}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0030"), "codes={codes:?}");
    let fns: usize = out
        .tree
        .children
        .iter()
        .filter(|c| matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::FnDecl))
        .count();
    assert_eq!(fns, 2);
}

#[test]
fn fn_param_missing_colon_emits_e0032() {
    let out = parse_str("mod M\nfn foo(x Int) {}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0032"), "codes={codes:?}");
}

#[test]
fn fn_param_list_stray_token_emits_e0031() {
    let out = parse_str("mod M\nfn foo(42, x: Int) {}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0031"), "codes={codes:?}");
    // Recovery: the named param after the stray still surfaces.
    let f = find_first(&out.tree, SyntaxKind::FnDecl).expect("FnDecl");
    let plist = find_first(f, SyntaxKind::ParamList).expect("ParamList");
    let params: usize = plist
        .children
        .iter()
        .filter(|c| matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::Param))
        .count();
    assert!(params >= 1, "expected at least one Param after recovery");
}

#[test]
fn fn_missing_open_brace_emits_e0035() {
    let out = parse_str("mod M\nfn foo() -> Int\nfn bar() {}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0035"), "codes={codes:?}");
}

#[test]
fn fn_unterminated_body_emits_e0036() {
    let out = parse_str("mod M\nfn foo() { let x = 1\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0036"), "codes={codes:?}");
}

#[test]
fn fn_tree_is_byte_complete() {
    let src = "mod M\nfn save(line: String) -> Unit effect File, Time {\n  let x = 1\n}\n";
    let out = parse_str(src);
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    let covered = covered_bytes(&out.tree);
    assert_eq!(covered, src.len());
}

fn find_first(node: &SyntaxNode, kind: SyntaxKind) -> Option<&SyntaxNode> {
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

fn covered_bytes(node: &SyntaxNode) -> usize {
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
