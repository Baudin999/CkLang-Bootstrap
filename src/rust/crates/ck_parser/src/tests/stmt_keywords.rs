//! Slice-15 statement-keyword tests: `catch`, `defer`, `return`,
//! `assert`.
//!
//! All four productions live inside a `Block`, so every fixture wraps
//! the statement under test in a function body — the production path
//! is exercised end-to-end through `parse_block_body` rather than via
//! the slice-10 `#[cfg(test)]` expression seam. Cross-coverage with the
//! slice-12 `LetStmt` / `ExprStmt` tests is intentional: slice 15 is
//! the first round of new statement keywords since `let`, so it has to
//! prove that the dispatch in `parse_block_body` keeps the slice-12
//! contracts (trailing-expression slot, `ExprStmt` wrapping, recovery on
//! a missing `;`) intact when the four new branches sit ahead of it.

use super::*;
use ck_lex::SyntaxKind;

fn first_block(out: &ParseOutput) -> &SyntaxNode {
    let f = find_first(&out.tree, SyntaxKind::FnDecl).expect("FnDecl");
    find_first(f, SyntaxKind::Block).expect("Block")
}

fn codes(out: &ParseOutput) -> Vec<&'static str> {
    out.diagnostics.iter().map(|d| d.code).collect()
}

fn children_of_kind(node: &SyntaxNode, kind: SyntaxKind) -> Vec<&SyntaxNode> {
    node.children
        .iter()
        .filter_map(|c| match c {
            ck_syntax::SyntaxChild::Node(n) if n.kind == kind => Some(&**n),
            _ => None,
        })
        .collect()
}

// -- CatchStmt happy paths --------------------------------------------

#[test]
fn catch_with_type_assert_binder_parses() {
    // Canonical shape from `docs/errors.md`: `catch(e: Err<T>) { ... }`.
    // The binder is a TypeAssertPattern (slice 13), folded greedily
    // before the closing `)`.
    let src = "mod M\nfn f() { catch (e: Err<DbErr>) { log(e); } }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let block = first_block(&out);
    let catches = children_of_kind(block, SyntaxKind::CatchStmt);
    assert_eq!(catches.len(), 1);
    assert!(find_first(catches[0], SyntaxKind::TypeAssertPattern).is_some());
    assert!(find_first(catches[0], SyntaxKind::Block).is_some());
}

#[test]
fn catch_with_wildcard_binder_parses() {
    // `catch(e: Err<_>) { ... }` — the wildcard is a TypeExpr-position
    // ident `_`, which slice-5 type parsing handles via its E0019 fallback.
    // For the parser's purposes the binder is still a TypeAssertPattern.
    // We use the simpler `_` binder form here to exercise the wildcard
    // pattern path: `catch(_) { ... }` binds nothing.
    let src = "mod M\nfn f() { catch (_) { log(); } }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let block = first_block(&out);
    let catches = children_of_kind(block, SyntaxKind::CatchStmt);
    assert_eq!(catches.len(), 1);
    assert!(find_first(catches[0], SyntaxKind::WildcardPattern).is_some());
}

#[test]
fn catch_followed_by_other_statements_parses() {
    // `catch` does not take a trailing `;`; the block loop must resume
    // cleanly at the next statement after the catch body's `}`.
    let src = "mod M\nfn f() { catch (e: Err<DbErr>) { log(e); } let x = 1; x }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let block = first_block(&out);
    assert_eq!(children_of_kind(block, SyntaxKind::CatchStmt).len(), 1);
    assert_eq!(children_of_kind(block, SyntaxKind::LetStmt).len(), 1);
}

#[test]
fn catch_body_is_a_real_block_with_inner_statements() {
    // The body is parsed via `parse_block`, so let-statements inside
    // the catch body project to LetStmt nodes — proves the production
    // shares the slice-11/12 block infrastructure.
    let src = "mod M\nfn f() { catch (e: Err<NetErr>) { let h = e; log(h); } }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let catch = find_first(&out.tree, SyntaxKind::CatchStmt).expect("CatchStmt");
    let body = find_first(catch, SyntaxKind::Block).expect("Block");
    assert_eq!(children_of_kind(body, SyntaxKind::LetStmt).len(), 1);
    assert_eq!(children_of_kind(body, SyntaxKind::ExprStmt).len(), 1);
}

// -- CatchStmt error recovery -----------------------------------------

#[test]
fn catch_without_open_paren_emits_e0066() {
    let src = "mod M\nfn f() { catch e: Err<T>) { } }\n";
    let out = parse_str(src);
    assert!(codes(&out).contains(&"E0066"), "codes={:?}", codes(&out));
}

#[test]
fn catch_without_close_paren_emits_e0067() {
    let src = "mod M\nfn f() { catch (e: Err<T> { } }\n";
    let out = parse_str(src);
    assert!(codes(&out).contains(&"E0067"), "codes={:?}", codes(&out));
}

#[test]
fn catch_without_open_brace_emits_e0068() {
    let src = "mod M\nfn f() { catch (e: Err<T>) }\n";
    let out = parse_str(src);
    assert!(codes(&out).contains(&"E0068"), "codes={:?}", codes(&out));
}

// -- DeferStmt happy paths --------------------------------------------

#[test]
fn defer_with_call_expression_parses() {
    let src = "mod M\nfn f() { defer f.close(); }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let block = first_block(&out);
    let defers = children_of_kind(block, SyntaxKind::DeferStmt);
    assert_eq!(defers.len(), 1);
    assert!(find_first(defers[0], SyntaxKind::CallExpr).is_some());
}

#[test]
fn defer_with_block_body_via_block_as_primary_parses() {
    // Multi-statement defer body uses the slice-11 block-as-primary
    // form. The outer `;` terminates the defer statement; the inner
    // `;` terminates the Log call inside the block. Two semicolons,
    // one statement-terminator rule.
    let src = "mod M\nfn f() { defer { Log::info(\"x\"); }; }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let block = first_block(&out);
    let defers = children_of_kind(block, SyntaxKind::DeferStmt);
    assert_eq!(defers.len(), 1);
    assert!(find_first(defers[0], SyntaxKind::Block).is_some());
}

// -- DeferStmt error recovery -----------------------------------------

#[test]
fn defer_without_expression_emits_e0048() {
    // `defer ;` — the expression slot is missing; parse_primary emits
    // E0048; the `;` consumes cleanly so E0055 does not also fire.
    let src = "mod M\nfn f() { defer ; }\n";
    let out = parse_str(src);
    assert!(codes(&out).contains(&"E0048"), "codes={:?}", codes(&out));
}

#[test]
fn defer_without_semicolon_emits_e0055() {
    let src = "mod M\nfn f() { defer f.close() }\n";
    let out = parse_str(src);
    assert!(codes(&out).contains(&"E0055"), "codes={:?}", codes(&out));
}

// -- ReturnStmt happy paths -------------------------------------------

#[test]
fn return_with_expression_parses() {
    let src = "mod M\nfn f() -> Int { return 42; }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let block = first_block(&out);
    let returns = children_of_kind(block, SyntaxKind::ReturnStmt);
    assert_eq!(returns.len(), 1);
    assert!(find_first(returns[0], SyntaxKind::Literal).is_some());
}

#[test]
fn bare_return_parses() {
    // `return;` is the bare-return form for `-> Unit` functions per
    // syntax.md. The grammar disambiguates with one peek at the
    // post-`return` token: a `;` means the expression slot is empty.
    let src = "mod M\nfn f() { return; }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let block = first_block(&out);
    let returns = children_of_kind(block, SyntaxKind::ReturnStmt);
    assert_eq!(returns.len(), 1);
    // No expression child under the bare return.
    assert!(find_first(returns[0], SyntaxKind::Literal).is_none());
    assert!(find_first(returns[0], SyntaxKind::PathExpr).is_none());
}

#[test]
fn return_with_binary_expression_parses() {
    let src = "mod M\nfn f() -> Int { return a + b; }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let block = first_block(&out);
    let returns = children_of_kind(block, SyntaxKind::ReturnStmt);
    assert!(find_first(returns[0], SyntaxKind::BinaryExpr).is_some());
}

// -- ReturnStmt error recovery ----------------------------------------

#[test]
fn return_without_semicolon_emits_e0055() {
    let src = "mod M\nfn f() -> Int { return 42 }\n";
    let out = parse_str(src);
    assert!(codes(&out).contains(&"E0055"), "codes={:?}", codes(&out));
}

// -- AssertStmt happy paths -------------------------------------------

#[test]
fn assert_with_binary_predicate_parses() {
    let src = "mod M\nfn f() { assert(l.length > 0); }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let block = first_block(&out);
    let asserts = children_of_kind(block, SyntaxKind::AssertStmt);
    assert_eq!(asserts.len(), 1);
    assert!(find_first(asserts[0], SyntaxKind::BinaryExpr).is_some());
}

#[test]
fn assert_with_simple_path_predicate_parses() {
    let src = "mod M\nfn f() { assert(p); }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let block = first_block(&out);
    assert_eq!(children_of_kind(block, SyntaxKind::AssertStmt).len(), 1);
}

// -- AssertStmt error recovery ----------------------------------------

#[test]
fn assert_without_open_paren_emits_e0064() {
    let src = "mod M\nfn f() { assert p > 0); }\n";
    let out = parse_str(src);
    assert!(codes(&out).contains(&"E0064"), "codes={:?}", codes(&out));
}

#[test]
fn assert_without_close_paren_emits_e0065() {
    let src = "mod M\nfn f() { assert(p > 0; }\n";
    let out = parse_str(src);
    assert!(codes(&out).contains(&"E0065"), "codes={:?}", codes(&out));
}

#[test]
fn assert_without_expression_emits_e0048() {
    // Empty parens — parse_primary fires E0048 from inside the parens.
    let src = "mod M\nfn f() { assert(); }\n";
    let out = parse_str(src);
    assert!(codes(&out).contains(&"E0048"), "codes={:?}", codes(&out));
}

#[test]
fn assert_without_semicolon_emits_e0055() {
    let src = "mod M\nfn f() { assert(p > 0) }\n";
    let out = parse_str(src);
    assert!(codes(&out).contains(&"E0055"), "codes={:?}", codes(&out));
}

// -- Composition across slice-15 statement keywords -------------------

#[test]
fn catch_defer_return_assert_compose_in_one_block() {
    // All four slice-15 statements in one block plus a slice-12 let.
    // Tests the dispatch order in parse_block_body: each keyword wins
    // its own slot without falling through to the speculative
    // expression parse (which would fire E0048 for these keywords).
    let src = "mod M\nfn f() -> Int {\n  catch (e: Err<DbErr>) { log(e); }\n  let x = 1;\n  defer cleanup();\n  assert(x > 0);\n  return x;\n}\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let block = first_block(&out);
    assert_eq!(children_of_kind(block, SyntaxKind::CatchStmt).len(), 1);
    assert_eq!(children_of_kind(block, SyntaxKind::LetStmt).len(), 1);
    assert_eq!(children_of_kind(block, SyntaxKind::DeferStmt).len(), 1);
    assert_eq!(children_of_kind(block, SyntaxKind::AssertStmt).len(), 1);
    assert_eq!(children_of_kind(block, SyntaxKind::ReturnStmt).len(), 1);
}

#[test]
fn malformed_keyword_statement_does_not_poison_block_loop() {
    // A defer with no `;` followed by a clean let — the block loop
    // must resume at the next token and parse the let cleanly. This
    // proves the slice-12 "missing `;` doesn't poison the rest of the
    // block" invariant holds for slice-15 statements too.
    let src = "mod M\nfn f() { defer f.close() let y = 2; y }\n";
    let out = parse_str(src);
    assert!(codes(&out).contains(&"E0055"), "codes={:?}", codes(&out));
    let block = first_block(&out);
    assert_eq!(children_of_kind(block, SyntaxKind::DeferStmt).len(), 1);
    assert_eq!(children_of_kind(block, SyntaxKind::LetStmt).len(), 1);
}

// -- Byte-completeness across slice-15 shapes -------------------------

#[test]
fn slice_15_tree_is_byte_complete() {
    for src in [
        // happy paths
        "mod M\nfn f() { catch (e: Err<DbErr>) { log(e); } }\n",
        "mod M\nfn f() { catch (_) { log(); } }\n",
        "mod M\nfn f() { catch (e: Err<NetErr>) { let h = e; log(h); } }\n",
        "mod M\nfn f() { defer f.close(); }\n",
        "mod M\nfn f() { defer { Log::info(\"x\"); }; }\n",
        "mod M\nfn f() -> Int { return 42; }\n",
        "mod M\nfn f() { return; }\n",
        "mod M\nfn f() -> Int { return a + b; }\n",
        "mod M\nfn f() { assert(l.length > 0); }\n",
        "mod M\nfn f() { assert(p); }\n",
        "mod M\nfn f() -> Int {\n  catch (e: Err<DbErr>) { log(e); }\n  let x = 1;\n  defer cleanup();\n  assert(x > 0);\n  return x;\n}\n",
        // error recoveries — round-trip must still hold per the
        // lossless-CST contract.
        "mod M\nfn f() { catch e: Err<T>) { } }\n",
        "mod M\nfn f() { catch (e: Err<T> { } }\n",
        "mod M\nfn f() { catch (e: Err<T>) }\n",
        "mod M\nfn f() { defer ; }\n",
        "mod M\nfn f() { defer f.close() }\n",
        "mod M\nfn f() -> Int { return 42 }\n",
        "mod M\nfn f() { assert p > 0); }\n",
        "mod M\nfn f() { assert(p > 0; }\n",
        "mod M\nfn f() { assert(); }\n",
        "mod M\nfn f() { assert(p > 0) }\n",
        "mod M\nfn f() { defer f.close() let y = 2; y }\n",
    ] {
        let out = parse_str(src);
        let rendered = ck_syntax::cst_to_source(&out.tree, src);
        assert_eq!(rendered, src, "round-trip failed for {src:?}");
    }
}
