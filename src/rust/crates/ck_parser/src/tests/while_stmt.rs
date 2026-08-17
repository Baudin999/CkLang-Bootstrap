//! `while<N>` statement tests (slice 22, re-homed MA1.1b; bound made
//! mandatory MA1.1).
//!
//! MA1.1 made the iteration bound MANDATORY (`while<N> c { b }` — the
//! iterative twin of `rec<N>`; `docs/decisions/decisions-scheduler-model.md` "Loops"), and
//! MA1.1b made `while` a block-bodied STATEMENT beside `for` (iteration is
//! a statement for BOTH loop forms — `docs/syntax.md` §Loops): the closing
//! `}` is the terminator, no `;`, and the slice-22 expression (primary)
//! production is retired — a `while` in expression position (`let _ =
//! while … { … };`) no longer parses.
//!
//! Covers: statement position followed by another statement AND by a tail
//! expression (the MA1.1b gap — the old expression production demanded a
//! `;` after the body, contradicting `docs/syntax.md` §Loops' own
//! examples); the `WhileBound` node + its AST reader; the bare-`while` /
//! malformed-bound diagnostics (E0123–E0125) including the
//! single-diagnostic recovery shape (E0123 with NO cascading E0036); and
//! byte-completeness through the production path.

use super::*;
use ck_lex::SyntaxKind;

fn first_while(out: &ParseOutput) -> &SyntaxNode {
    find_first(&out.tree, SyntaxKind::WhileStmt).expect("WhileStmt")
}

fn codes(out: &ParseOutput) -> Vec<&'static str> {
    out.diagnostics.iter().map(|d| d.code).collect()
}

fn count_while_stmts(node: &SyntaxNode) -> usize {
    let mut n = usize::from(node.kind == SyntaxKind::WhileStmt);
    for child in &node.children {
        if let ck_syntax::SyntaxChild::Node(c) = child {
            n += count_while_stmts(c);
        }
    }
    n
}

// -- Statement position (the MA1.1b contract) ---------------------------

#[test]
fn while_followed_by_another_statement_parses() {
    // The closing `}` terminates the loop — no `;` — and the block loop
    // continues into the next statement, exactly like `for` / `trap`.
    let src = "mod M\nfn f(c: Bool) { while<8> c { step(); } log(); }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let w = find_first(&out.tree, SyntaxKind::WhileStmt).expect("WhileStmt");
    assert!(find_first(w, SyntaxKind::Block).is_some());
}

#[test]
fn while_followed_by_tail_expression_parses() {
    // The coordinator-probe shape the MA1.1 goldens missed: a
    // statement-position loop with a trailing expression after it.
    let src = "mod M\nfn f() -> Int { while<8> 1 == 2 { let x = 1; } 42 }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let w = find_first(&out.tree, SyntaxKind::WhileStmt).expect("WhileStmt");
    assert!(
        find_first(w, SyntaxKind::LetStmt).is_some(),
        "the loop body's statement stays inside the loop"
    );
}

#[test]
fn while_as_only_body_item_parses() {
    let src = "mod M\nfn f(c: Bool) { while<8> c { step() } }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    assert!(find_first(&out.tree, SyntaxKind::WhileStmt).is_some());
}

#[test]
fn nested_while_in_body_parses() {
    let src = "mod M\nfn f(a: Bool, b: Bool) { while<8> a { while<4> b { step(); } } }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    assert_eq!(count_while_stmts(&out.tree), 2);
}

#[test]
fn for_statement_mid_block_parses() {
    // The `for` twin of the statement-position contract, pinned here so the
    // two loop forms can never diverge again: a `for` mid-block followed by
    // a statement and a tail expression.
    let src = "mod M\nfn f(xs: List<Int, 4>) -> Int { for x in xs { g(x); } h(); 42 }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    assert!(find_first(&out.tree, SyntaxKind::ForStmt).is_some());
}

#[test]
fn while_in_expression_position_no_longer_parses() {
    // MA1.1b retired the slice-22 expression production: iteration is a
    // statement, so a `while` cannot be a `let` RHS. The diagnostic comes
    // from `parse_primary` (no `while` primary exists any more).
    let src = "mod M\nfn f(c: Bool) { let _ = while<8> c { step() }; }\n";
    let out = parse_str(src);
    assert!(
        !out.diagnostics.is_empty(),
        "a while in expression position must be rejected"
    );
}

// -- Condition shapes (Pratt composition, unchanged by the re-home) -----

#[test]
fn condition_shapes_parse() {
    for (src_cond, inner) in [
        ("c", SyntaxKind::PathExpr),
        ("a + b", SyntaxKind::BinaryExpr),
        ("is_ready(x)", SyntaxKind::CallExpr),
        ("parts.has_more", SyntaxKind::MemberExpr),
    ] {
        let src = format!("mod M\nfn f() {{ while<8> {src_cond} {{ step(); }} }}\n");
        let out = parse_str(&src);
        assert!(
            out.diagnostics.is_empty(),
            "cond={src_cond:?} diags={:?}",
            out.diagnostics
        );
        let w = find_first(&out.tree, SyntaxKind::WhileStmt).expect("WhileStmt");
        assert!(find_first(w, inner).is_some(), "cond={src_cond:?}");
    }
}

// -- The `<N>` bound slot (MA1.1) ---------------------------------------

#[test]
fn while_bound_wraps_in_a_while_bound_node() {
    // `while<8> c { … }` — the `< 8 >` marker is one `WhileBound` node
    // (the `RecBound` shape), and the bound literal sits inside it.
    let src = "mod M\nfn f(c: Bool) { while<8> c { step(); } }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let w = first_while(&out);
    let bound = find_first(w, SyntaxKind::WhileBound).expect("WhileBound");
    assert!(
        bound
            .children
            .iter()
            .any(|c| matches!(c, ck_syntax::SyntaxChild::Token(t) if t.kind == SyntaxKind::IntLit)),
        "the bound literal is a token child of the WhileBound node",
    );
}

#[test]
fn while_bound_reads_back_through_the_ast_wrapper() {
    // The `ck_syntax::WhileStmt` wrapper reads `N` back off the marker —
    // the `recursion_depth` reader shape the resolver's lowering uses.
    let src = "mod M\nfn f(c: Bool) { while<64> c { step(); } }\n";
    let out = parse_str(src);
    let w = ck_syntax::WhileStmt::from_node(first_while(&out)).expect("wrapper");
    assert_eq!(w.bound(src), Some(64));
    assert!(w.condition().is_some(), "condition node found");
    assert!(w.body().is_some(), "body block found");
}

#[test]
fn bare_while_emits_e0123_alone_without_a_cascade() {
    // No `<N>` after the keyword — the hard bare-`while` error, and ONLY
    // it: recovery parses the condition + body, the closing `}` terminates
    // the statement, and the following statement + block close parse clean
    // (the MA1.1b probe produced E0123 + a cascading E0036).
    let src = "mod M\nfn f() { while 1 == 2 { let x = 1; } step(); }\n";
    let out = parse_str(src);
    assert_eq!(codes(&out), vec!["E0123"], "diags={:?}", out.diagnostics);
    let w = first_while(&out);
    assert!(
        find_first(w, SyntaxKind::Block).is_some(),
        "recovery still parses the body"
    );
}

#[test]
fn bare_while_with_comparison_condition_emits_e0123_not_a_bound() {
    // `while x < 3 { … }` — the `<` here belongs to the CONDITION, not a
    // bound: the bound slot opens only DIRECTLY after the keyword, so this
    // is a bare `while` (E0123) whose condition is the comparison.
    let src = "mod M\nfn f(x: Int) { while x < 3 { step(); } }\n";
    let out = parse_str(src);
    assert_eq!(codes(&out), vec!["E0123"], "diags={:?}", out.diagnostics);
    let w = first_while(&out);
    assert!(
        find_first(w, SyntaxKind::WhileBound).is_none(),
        "no bound node is fabricated"
    );
    assert!(find_first(w, SyntaxKind::BinaryExpr).is_some());
}

#[test]
fn a_const_name_is_a_bound_and_parses_as_an_ordinary_path() {
    // Law 1: the bound is a number the compiler computes from source, and the
    // number a `const` derives is such a number. The name is wrapped in a
    // `PathExpr` — an ordinary reference — so resolution binds it with the same
    // rule it binds every other name, and no bound has to be written twice.
    let src = "mod M\nconst LIMIT: Int = 8;\nfn f(c: Bool) { while<LIMIT> c { step(); } }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let w = first_while(&out);
    let marker = find_first(w, SyntaxKind::WhileBound).expect("WhileBound");
    let path = find_first(marker, SyntaxKind::PathExpr).expect("the bound is a path");
    assert!(
        ck_syntax::WhileStmt::from_node(w)
            .expect("WhileStmt")
            .bound_path()
            .is_some_and(|p| std::ptr::eq(p, path)),
        "the AST reader finds the same node",
    );
    assert!(
        ck_syntax::WhileStmt::from_node(w)
            .expect("WhileStmt")
            .bound(src)
            .is_none(),
        "a const bound carries no literal — the two readers are exclusive",
    );
    // The condition is still the condition: the marker closed on `>`.
    assert!(find_first(w, SyntaxKind::Block).is_some());
}

#[test]
fn a_bound_name_does_not_swallow_the_condition() {
    // `while<LIMIT> x < 3 { … }` — the marker takes ONE name and closes on the
    // first `>`; the comparison after it belongs to the condition.
    let src = "mod M\nconst LIMIT: Int = 8;\nfn f(x: Int) { while<LIMIT> x < 3 { step(); } }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let w = first_while(&out);
    assert!(
        find_first(w, SyntaxKind::BinaryExpr).is_some(),
        "the condition parsed as a comparison",
    );
}

#[test]
fn missing_bound_literal_emits_e0124() {
    // `while<> c { … }` — the `<` opened the bound but no integer follows.
    let src = "mod M\nfn f(c: Bool) { while<> c { step(); } }\n";
    let out = parse_str(src);
    assert!(codes(&out).contains(&"E0124"), "codes={:?}", codes(&out));
}

#[test]
fn unclosed_bound_emits_e0125() {
    // `while<8 c { … }` — the bound literal parsed but the `>` is missing.
    let src = "mod M\nfn f(c: Bool) { while<8 c { step(); } }\n";
    let out = parse_str(src);
    assert!(codes(&out).contains(&"E0125"), "codes={:?}", codes(&out));
}

// -- Body diagnostics ---------------------------------------------------

#[test]
fn missing_body_brace_emits_e0082() {
    // `while<8> c 1` — the condition parses as `c`, then the cursor is on
    // a non-`{` token, so E0082 fires.
    let src = "mod M\nfn f(c: Bool) { while<8> c 1 }\n";
    let out = parse_str(src);
    assert!(codes(&out).contains(&"E0082"), "codes={:?}", codes(&out));
}

#[test]
fn missing_body_brace_at_eof_emits_e0082() {
    // EOF where the body brace should be.
    let src = "mod M\nfn f(c: Bool) { while<8> c";
    let out = parse_str(src);
    assert!(codes(&out).contains(&"E0082"), "codes={:?}", codes(&out));
}

// -- Byte-completeness --------------------------------------------------

#[test]
fn while_tree_is_byte_complete() {
    for src in [
        "mod M\nfn f(c: Bool) { while<8> c { step(); } }\n",
        "mod M\nfn f() -> Int { while<8> 1 == 2 { let x = 1; } 42 }\n",
        "mod M\nfn f(a: Bool, b: Bool) { while<8> a { while<4> b { step(); } } }\n",
        "mod M\nfn f(c: Bool) { while<8> is_ready(x) { step(); } log(); }\n",
    ] {
        let out = parse_str(src);
        assert_eq!(
            ck_syntax::cst_to_source(&out.tree, src),
            src,
            "round-trip failed for {src:?}"
        );
    }
}
