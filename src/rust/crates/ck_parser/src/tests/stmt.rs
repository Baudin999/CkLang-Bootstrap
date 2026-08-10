//! Slice-12 statement-production tests.
//!
//! Slice 12 fills the `Stmt*` slot inside `Block`: `let` bindings and
//! expression statements, both terminated by `;`. These tests exercise
//! the new productions through `parse_str` (real `fn` decls wrapping
//! the block under test); block-level shapes (empty body, trailing
//! expression, block-as-primary, error recovery at the `}` boundary)
//! remain covered by `tests/block.rs`.

use super::*;
use ck_lex::SyntaxKind;

fn first_block(out: &ParseOutput) -> &SyntaxNode {
    let f = find_first(&out.tree, SyntaxKind::FnDecl).expect("FnDecl");
    find_first(f, SyntaxKind::Block).expect("Block")
}

fn block_let_stmts(block: &SyntaxNode) -> Vec<&SyntaxNode> {
    block
        .children
        .iter()
        .filter_map(|c| match c {
            ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::LetStmt => Some(&**n),
            _ => None,
        })
        .collect()
}

fn block_expr_stmts(block: &SyntaxNode) -> Vec<&SyntaxNode> {
    block
        .children
        .iter()
        .filter_map(|c| match c {
            ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::ExprStmt => Some(&**n),
            _ => None,
        })
        .collect()
}

// -- LetStmt happy paths ----------------------------------------------

#[test]
fn let_stmt_simple_parses_cleanly() {
    let out = parse_str("mod M\nfn f() -> Int { let x = 1; x }\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let block = first_block(&out);
    let lets = block_let_stmts(block);
    assert_eq!(lets.len(), 1);
    // The `let` token and the `=` token are direct children of the LetStmt.
    let has_let = lets[0]
        .children
        .iter()
        .any(|c| matches!(c, ck_syntax::SyntaxChild::Token(t) if t.kind == SyntaxKind::Let));
    let has_eq = lets[0]
        .children
        .iter()
        .any(|c| matches!(c, ck_syntax::SyntaxChild::Token(t) if t.kind == SyntaxKind::Eq));
    let has_semi = lets[0]
        .children
        .iter()
        .any(|c| matches!(c, ck_syntax::SyntaxChild::Token(t) if t.kind == SyntaxKind::Semicolon));
    assert!(has_let && has_eq && has_semi);
}

#[test]
fn let_stmt_with_type_annotation_carries_type_expr() {
    let out = parse_str("mod M\nfn f() -> Int { let x: Int = 1; x }\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let block = first_block(&out);
    let lets = block_let_stmts(block);
    assert_eq!(lets.len(), 1);
    // The optional type annotation projects to a TypeExpr child under
    // the LetStmt — same node kind as fn parameters and record fields,
    // so consumers walk all three through one accessor.
    assert!(find_first(lets[0], SyntaxKind::TypeExpr).is_some());
}

#[test]
fn multiple_let_statements_then_trailing_expression() {
    let out = parse_str("mod M\nfn f() -> Int { let x = 1; let y = 2; x + y }\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let block = first_block(&out);
    let lets = block_let_stmts(block);
    assert_eq!(lets.len(), 2);
    // Trailing `x + y` is a bare BinaryExpr under Block (NOT wrapped
    // in ExprStmt) because the block's trailing-expression slot has
    // no `;`. This is the contract that distinguishes implicit-return
    // from expression-statement.
    assert!(find_first(block, SyntaxKind::BinaryExpr).is_some());
    assert!(block_expr_stmts(block).is_empty());
}

#[test]
fn let_mut_stmt_keeps_the_mut_token_inside_the_let() {
    // `let mut i = 0;` — the `mut` marker between `let` and the pattern parses
    // cleanly and stays a direct token child of the `LetStmt` (the CST link
    // `ck_syntax::ast::LetStmt::is_mut` reads to mark a mutable local). The
    // pattern / `=` / `;` slots are unaffected.
    let out = parse_str("mod M\nfn f() -> Int { let mut i = 0; i }\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let block = first_block(&out);
    let lets = block_let_stmts(block);
    assert_eq!(lets.len(), 1);
    let has_mut = lets[0]
        .children
        .iter()
        .any(|c| matches!(c, ck_syntax::SyntaxChild::Token(t) if t.kind == SyntaxKind::Mut));
    let has_eq = lets[0]
        .children
        .iter()
        .any(|c| matches!(c, ck_syntax::SyntaxChild::Token(t) if t.kind == SyntaxKind::Eq));
    assert!(has_mut, "the `mut` token must be a child of the LetStmt");
    assert!(has_eq, "the `=` slot still parses after `let mut`");
    // The binder pattern is still an IdentPattern — `mut` did not consume it.
    assert!(find_first(lets[0], SyntaxKind::IdentPattern).is_some());
}

#[test]
fn let_mut_with_type_annotation_parses() {
    // `let mut i: Int = 0;` — `mut` composes with the `: Type` annotation slot.
    let out = parse_str("mod M\nfn f() -> Int { let mut i: Int = 0; i }\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let block = first_block(&out);
    let lets = block_let_stmts(block);
    assert_eq!(lets.len(), 1);
    assert!(
        lets[0]
            .children
            .iter()
            .any(|c| matches!(c, ck_syntax::SyntaxChild::Token(t) if t.kind == SyntaxKind::Mut))
    );
    assert!(find_first(lets[0], SyntaxKind::TypeExpr).is_some());
}

#[test]
fn plain_let_has_no_mut_token() {
    // A plain `let x = 1;` carries no `Mut` token — the immutable default.
    let out = parse_str("mod M\nfn f() -> Int { let x = 1; x }\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let block = first_block(&out);
    let lets = block_let_stmts(block);
    assert!(
        !lets[0]
            .children
            .iter()
            .any(|c| matches!(c, ck_syntax::SyntaxChild::Token(t) if t.kind == SyntaxKind::Mut)),
        "a plain `let` must carry no `mut` marker"
    );
}

// -- ExprStmt happy paths ---------------------------------------------

#[test]
fn expr_statement_wraps_expression_with_semicolon() {
    // `foo();` is an expression statement — the `;` flips the
    // post-expression check, retroactively wrapping the call in
    // an ExprStmt node. The block also has a trailing `1` (bare).
    let out = parse_str("mod M\nfn f() -> Int { foo(); 1 }\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let block = first_block(&out);
    let stmts = block_expr_stmts(block);
    assert_eq!(stmts.len(), 1);
    assert!(find_first(stmts[0], SyntaxKind::CallExpr).is_some());
}

#[test]
fn expr_statement_alone_is_legal_no_trailing_expression() {
    // A block with one ExprStmt and no trailing expression is well-formed
    // (the function returns `Unit`, the implicit-return slot is empty).
    let out = parse_str("mod M\nfn f() { log(); }\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let block = first_block(&out);
    assert_eq!(block_expr_stmts(block).len(), 1);
    // No bare expression sits directly under Block.
    let bare_exprs: usize = block
        .children
        .iter()
        .filter(|c| {
            matches!(
                c,
                ck_syntax::SyntaxChild::Node(n)
                    if matches!(
                        n.kind,
                        SyntaxKind::CallExpr
                            | SyntaxKind::PathExpr
                            | SyntaxKind::Literal
                            | SyntaxKind::BinaryExpr
                    )
            )
        })
        .count();
    assert_eq!(bare_exprs, 0);
}

#[test]
fn mixed_let_and_expr_statements_with_trailing_expression() {
    let out = parse_str("mod M\nfn f() -> Int { let x = 1; foo(); x }\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let block = first_block(&out);
    assert_eq!(block_let_stmts(block).len(), 1);
    assert_eq!(block_expr_stmts(block).len(), 1);
    // Trailing PathExpr is a direct child of Block, not wrapped in
    // ExprStmt — same contract as the multi-let test above.
    let trailing_path: usize = block
        .children
        .iter()
        .filter(|c| matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::PathExpr))
        .count();
    assert_eq!(trailing_path, 1);
}

// -- LetStmt error recovery -------------------------------------------

#[test]
fn let_without_name_emits_e0053() {
    let out = parse_str("mod M\nfn f() { let = 1; }\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0053"), "codes={codes:?}");
    // Recovery: the rest of the let still parses, so a LetStmt node exists.
    assert!(find_first(&out.tree, SyntaxKind::LetStmt).is_some());
}

#[test]
fn let_without_eq_emits_e0054() {
    let out = parse_str("mod M\nfn f() { let x 1; }\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0054"), "codes={codes:?}");
}

#[test]
fn let_without_rhs_emits_e0048() {
    // `let x = ;` — the `=` is present but there's no expression after it.
    // parse_expr emits E0048 from parse_primary; the `;` still consumes
    // cleanly, so E0055 is NOT also raised.
    let out = parse_str("mod M\nfn f() { let x = ; }\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0048"), "codes={codes:?}");
    assert!(!codes.contains(&"E0055"), "codes={codes:?}");
}

#[test]
fn let_without_semicolon_at_block_end_emits_e0055() {
    // `{ let x = 1 }` — close-brace stands in for the missing `;`, so
    // E0055 is raised but the block still closes cleanly (no E0036).
    let out = parse_str("mod M\nfn f() { let x = 1 }\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0055"), "codes={codes:?}");
    assert!(!codes.contains(&"E0036"), "codes={codes:?}");
}

#[test]
fn let_recovers_into_next_statement() {
    // A missing `;` doesn't poison the rest of the block — the loop
    // re-enters at the next token and parses the second `let` cleanly.
    let out = parse_str("mod M\nfn f() { let x = 1 let y = 2; y }\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0055"), "codes={codes:?}");
    let block = first_block(&out);
    assert_eq!(block_let_stmts(block).len(), 2);
}

// -- BlockExprStmt: `}` terminates a statement-position `if` / `match` --
//
// Owner ruling, 2026-08-10 (`docs/syntax.md` §Statements): the two
// brace-terminated expression primaries self-terminate on their closing
// `}` in statement position, exactly as `catch` / `for` / `while` do. The
// `;` spelling stays legal — this is an addition, not a replacement.

#[test]
fn two_if_statements_need_no_semicolon_between_them() {
    // A trailing `0` keeps BOTH `if`s in statement position — the last one
    // before a `}` would otherwise take the trailing-expression slot, which
    // is the separate contract asserted below.
    let out = parse_str("mod M\nfn f() -> Int { if a { g(); } if b { h(); } 0 }\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let block = first_block(&out);
    assert_eq!(
        block_expr_stmts(block).len(),
        2,
        "both `if`s are statements — neither is the block's trailing slot",
    );
}

#[test]
fn two_match_statements_need_no_semicolon_between_them() {
    // The rule is general: it was written for `if`, but `match` is the
    // primitive `if` desugars to and carries the identical shape.
    let out = parse_str("mod M\nfn f() -> Int { match a { _ -> { } } match b { _ -> { } } 0 }\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    assert_eq!(block_expr_stmts(first_block(&out)).len(), 2);
}

#[test]
fn a_semicolon_after_the_brace_stays_legal() {
    // The corpus has ~44 `};` statement terminators written before the
    // ruling; the addition must not invalidate any of them.
    let out = parse_str("mod M\nfn f() { if a { g(); }; if b { h(); }; }\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    assert_eq!(block_expr_stmts(first_block(&out)).len(), 2);
}

#[test]
fn a_trailing_if_is_still_the_blocks_value_not_a_statement() {
    // `}` follows the `if`, so the trailing-expression slot wins — the `if`
    // stays bare under `Block`, never wrapped in an `ExprStmt`.
    let out = parse_str("mod M\nfn f() -> Int { if a { 1 } else { 2 } }\n");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let block = first_block(&out);
    assert_eq!(block_expr_stmts(block).len(), 0);
    assert!(
        block
            .children
            .iter()
            .any(|c| matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::IfExpr)),
        "the trailing `if` is a direct child of the block",
    );
}

#[test]
fn an_if_that_continues_into_an_operator_still_needs_its_semicolon() {
    // The narrowing case the rule must NOT swallow: this expression merely
    // STARTS with `if` — it ends on `n`, so it is an ordinary `Expr` and the
    // missing `;` is still E0036. Only the token the production finished on
    // can tell the two apart.
    let out = parse_str("mod M\nfn f() -> Int { if a { 1 } else { 2 } + n\n  n\n}\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0036"), "codes={codes:?}");
}

// -- Byte-completeness across statement shapes ------------------------

#[test]
fn statement_tree_is_byte_complete() {
    for src in [
        "mod M\nfn f() -> Int { let x = 1; x }\n",
        "mod M\nfn f() -> Int { let x: Int = 1; x }\n",
        "mod M\nfn f() -> Int { let x = 1; let y = 2; x + y }\n",
        "mod M\nfn f() -> Int { foo(); 1 }\n",
        "mod M\nfn f() { log(); }\n",
        // A `BlockExprStmt` wraps the expression WITHOUT consuming a `;`
        // that is not there — the lossless-CST contract has to survive an
        // `ExprStmt` whose last token is the expression's own `}`.
        "mod M\nfn f() { if a { g(); } if b { h(); } }\n",
        "mod M\nfn f() { match a { _ -> { } } h(); }\n",
        // Error recoveries must also round-trip — the lossless-CST
        // contract holds even when the parser inserted zero-width
        // Error nodes.
        "mod M\nfn f() { let = 1; }\n",
        "mod M\nfn f() { let x 1; }\n",
        "mod M\nfn f() { let x = ; }\n",
        "mod M\nfn f() { let x = 1 }\n",
    ] {
        let out = parse_str(src);
        let rendered = ck_syntax::cst_to_source(&out.tree, src);
        assert_eq!(rendered, src, "round-trip failed for {src:?}");
    }
}
