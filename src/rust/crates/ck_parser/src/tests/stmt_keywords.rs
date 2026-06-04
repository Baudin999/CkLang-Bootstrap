//! Slice-15 statement-keyword tests: `catch`, `defer`, `return`.
//! Slice 16 extended the file with `for`-loop tests. (`assert` was a
//! slice-15 statement keyword originally; it was retired when the assert
//! model moved to the ambient `Assert` effect — `Assert::*` now parses as
//! an ordinary call-expression, covered below.)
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
    // `catch(_) { ... }` — the bare wildcard *pattern* (a `WildcardPattern`,
    // not a typed binder): a catch-all that binds nothing. Distinct from
    // `catch(e: _)` (the typed wildcard `WildcardType`, binding the `Error`
    // existential) covered by `catch_wildcard_type_binder_parses`.
    let src = "mod M\nfn f() { catch (_) { log(); } }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let block = first_block(&out);
    let catches = children_of_kind(block, SyntaxKind::CatchStmt);
    assert_eq!(catches.len(), 1);
    assert!(find_first(catches[0], SyntaxKind::WildcardPattern).is_some());
}

#[test]
fn catch_wildcard_type_binder_parses() {
    // `catch(e: _) { ... }` — the canonical wildcard catch binding the `Error`
    // existential (TY8). The `_` is a standalone `WildcardType` (slice 5's type
    // grammar accepts it as a type head), wrapped in the binder's
    // `TypeAssertPattern`. No E0019: a bare `_` is a valid standalone type now.
    let src = "mod M\nfn f() { catch (e: _) { log(e); } }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let catch = find_first(&out.tree, SyntaxKind::CatchStmt).expect("CatchStmt");
    let assert_pat = find_first(catch, SyntaxKind::TypeAssertPattern).expect("TypeAssertPattern");
    assert!(find_first(assert_pat, SyntaxKind::WildcardType).is_some());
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

// -- `Assert::*` is a call-expression, not a statement ----------------
//
// `assert` is no longer a keyword and there is no `AssertStmt`: the
// ambient `Assert` effect's ops (`Assert::guard`, `Assert::check`, …)
// parse as ordinary path-expression calls wrapped in an `ExprStmt` (see
// docs/assert.md). These tests pin that there is no dedicated assert
// production — the call shape goes through the speculative expression
// parse like any other call, with no assert-specific diagnostics.

#[test]
fn assert_guard_parses_as_a_call_expression() {
    let src = "mod M\nfn f() { Assert::guard(l.length > 0); }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let block = first_block(&out);
    // It is an ordinary expression statement, not a statement keyword.
    assert_eq!(children_of_kind(block, SyntaxKind::ExprStmt).len(), 1);
    assert!(find_first(block, SyntaxKind::CallExpr).is_some());
    assert!(find_first(block, SyntaxKind::BinaryExpr).is_some());
}

#[test]
fn assert_check_with_hint_parses_as_a_call_expression() {
    let src = "mod M\nfn f() { Assert::check(p, \"p holds\"); }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let block = first_block(&out);
    assert_eq!(children_of_kind(block, SyntaxKind::ExprStmt).len(), 1);
    assert!(find_first(block, SyntaxKind::CallExpr).is_some());
}

// -- ForStmt happy paths (slice 16) -----------------------------------

#[test]
fn for_with_ident_pattern_parses() {
    // Canonical shape from `docs/syntax.md#loops`: `for x in xs { ... }`.
    let src = "mod M\nfn f() { for x in xs { log(x); } }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let block = first_block(&out);
    let fors = children_of_kind(block, SyntaxKind::ForStmt);
    assert_eq!(fors.len(), 1);
    assert!(find_first(fors[0], SyntaxKind::IdentPattern).is_some());
    assert!(find_first(fors[0], SyntaxKind::Block).is_some());
}

#[test]
fn for_with_wildcard_binder_parses() {
    // `for _ in xs { ... }` — discards the element, iterates for side
    // effects only.
    let src = "mod M\nfn f() { for _ in xs { tick(); } }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let block = first_block(&out);
    let fors = children_of_kind(block, SyntaxKind::ForStmt);
    assert_eq!(fors.len(), 1);
    assert!(find_first(fors[0], SyntaxKind::WildcardPattern).is_some());
}

#[test]
fn for_with_type_assert_binder_parses() {
    // The slice-13 greedy `: TypeExpr` suffix folds before `in`, so
    // `for x: User in users { ... }` parses with a TypeAssertPattern
    // binder for free — same mechanism that gives `catch(e: Err<T>)`
    // its shape.
    let src = "mod M\nfn f() { for x: User in users { log(x); } }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let fr = find_first(&out.tree, SyntaxKind::ForStmt).expect("ForStmt");
    assert!(find_first(fr, SyntaxKind::TypeAssertPattern).is_some());
}

#[test]
fn for_body_is_a_real_block_with_inner_statements() {
    // The body is parsed via `parse_block`, so let-statements inside
    // project to LetStmt nodes — proves the production shares the
    // slice-11/12 block infrastructure.
    let src = "mod M\nfn f() { for n in ns { let m = n; log(m); } }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let fr = find_first(&out.tree, SyntaxKind::ForStmt).expect("ForStmt");
    let body = find_first(fr, SyntaxKind::Block).expect("Block");
    assert_eq!(children_of_kind(body, SyntaxKind::LetStmt).len(), 1);
    assert_eq!(children_of_kind(body, SyntaxKind::ExprStmt).len(), 1);
}

#[test]
fn for_followed_by_other_statements_parses() {
    // `for` does not take a trailing `;`; the block loop must resume
    // cleanly at the next statement after the body's `}` — same
    // contract `catch` exercises in slice 15.
    let src = "mod M\nfn f() { for x in xs { log(x); } let y = 1; y }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let block = first_block(&out);
    assert_eq!(children_of_kind(block, SyntaxKind::ForStmt).len(), 1);
    assert_eq!(children_of_kind(block, SyntaxKind::LetStmt).len(), 1);
}

#[test]
fn for_with_call_expression_iterable_parses() {
    // The iterable slot is any expression. A call (`xs.filter(p)`) tests
    // that the slice-10 Pratt parser stops cleanly at the body `{` —
    // same property `parse_match_expr` relies on for its scrutinee.
    let src = "mod M\nfn f() { for x in xs.filter(p) { log(x); } }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let fr = find_first(&out.tree, SyntaxKind::ForStmt).expect("ForStmt");
    assert!(find_first(fr, SyntaxKind::CallExpr).is_some());
}

// -- ForStmt error recovery (slice 16) --------------------------------

#[test]
fn for_without_pattern_emits_e0069() {
    // `for in xs { ... }` — the binder slot is empty; the slot-specific
    // E0069 fires (not the generic E0056 from parse_pattern_primary).
    let src = "mod M\nfn f() { for in xs { log(); } }\n";
    let out = parse_str(src);
    assert!(codes(&out).contains(&"E0069"), "codes={:?}", codes(&out));
}

#[test]
fn for_without_in_emits_e0070() {
    let src = "mod M\nfn f() { for x xs { log(x); } }\n";
    let out = parse_str(src);
    assert!(codes(&out).contains(&"E0070"), "codes={:?}", codes(&out));
}

#[test]
fn for_without_open_brace_emits_e0071() {
    // `for x in xs` with no body — E0071 at the cursor, the for-node
    // closes without a body, and the outer block's close `}` is still
    // parsed as the block's closer (proving recovery doesn't poison
    // the enclosing scope).
    let src = "mod M\nfn f() { for x in xs }\n";
    let out = parse_str(src);
    assert!(codes(&out).contains(&"E0071"), "codes={:?}", codes(&out));
}

// -- Composition across slice-15 statement keywords -------------------

#[test]
fn catch_defer_return_for_compose_with_a_call_in_one_block() {
    // All slice-15 + slice-16 statement keywords in one block plus a
    // slice-12 let and an `Assert::guard(...)` call. Tests the dispatch
    // order in parse_block_body: each keyword wins its own slot without
    // falling through to the speculative expression parse, while the
    // `Assert::*` call goes *through* that speculative parse as an
    // ExprStmt (it is not a statement keyword).
    let src = "mod M\nfn f() -> Int {\n  catch (e: Err<DbErr>) { log(e); }\n  let x = 1;\n  for n in ns { log(n); }\n  defer cleanup();\n  Assert::guard(x > 0);\n  return x;\n}\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let block = first_block(&out);
    assert_eq!(children_of_kind(block, SyntaxKind::CatchStmt).len(), 1);
    assert_eq!(children_of_kind(block, SyntaxKind::LetStmt).len(), 1);
    assert_eq!(children_of_kind(block, SyntaxKind::ForStmt).len(), 1);
    assert_eq!(children_of_kind(block, SyntaxKind::DeferStmt).len(), 1);
    assert_eq!(children_of_kind(block, SyntaxKind::ExprStmt).len(), 1);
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

// -- Byte-completeness across slice-15 + slice-16 shapes --------------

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
        "mod M\nfn f() { Assert::guard(l.length > 0); }\n",
        "mod M\nfn f() { Assert::check(p, \"p holds\"); }\n",
        "mod M\nfn f() { for x in xs { log(x); } }\n",
        "mod M\nfn f() { for _ in xs { tick(); } }\n",
        "mod M\nfn f() { for x: User in users { log(x); } }\n",
        "mod M\nfn f() { for n in ns { let m = n; log(m); } }\n",
        "mod M\nfn f() { for x in xs.filter(p) { log(x); } }\n",
        "mod M\nfn f() -> Int {\n  catch (e: Err<DbErr>) { log(e); }\n  let x = 1;\n  for n in ns { log(n); }\n  defer cleanup();\n  Assert::guard(x > 0);\n  return x;\n}\n",
        // error recoveries — round-trip must still hold per the
        // lossless-CST contract.
        "mod M\nfn f() { catch e: Err<T>) { } }\n",
        "mod M\nfn f() { catch (e: Err<T> { } }\n",
        "mod M\nfn f() { catch (e: Err<T>) }\n",
        "mod M\nfn f() { defer ; }\n",
        "mod M\nfn f() { defer f.close() }\n",
        "mod M\nfn f() -> Int { return 42 }\n",
        "mod M\nfn f() { defer f.close() let y = 2; y }\n",
        "mod M\nfn f() { for in xs { log(); } }\n",
        "mod M\nfn f() { for x xs { log(x); } }\n",
        "mod M\nfn f() { for x in xs }\n",
    ] {
        let out = parse_str(src);
        let rendered = ck_syntax::cst_to_source(&out.tree, src);
        assert_eq!(rendered, src, "round-trip failed for {src:?}");
    }
}
