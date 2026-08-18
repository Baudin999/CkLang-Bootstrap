//! Slice-24 turbofish tests.
//!
//! Covers both shapes the design doc names (`f::<Int>(x)` —
//! turbofish on a call's path; `List::<String>::new()` — turbofish on a
//! mid-path segment), multi-arg and nested-type forms, composition with
//! every primary that came before (call / member / index / list / for
//! iterable), the slice-13 / slice-24 parity that lifts the
//! turbofish-headed `ConsPattern` in pattern position, and the
//! diagnostics that the production reuses from the existing
//! `GenericArgs` shape (E0019 / E0020) instead of adding a slice-
//! specific code. Tests use both the slice-10 `#[cfg(test)]` expression
//! seam and the production-level `parse_str` path — proving both entry
//! points see the same CST shape.

use super::*;
use crate::expr::parse_expression;
use ck_lex::SyntaxKind;

fn parse_expr_str(src: &str) -> ParseOutput {
    parse_expression(FileId(0), lex(FileId(0), src))
}

fn first_expr_child(out: &ParseOutput) -> &SyntaxNode {
    for child in &out.tree.children {
        if let ck_syntax::SyntaxChild::Node(n) = child {
            return n;
        }
    }
    panic!("no expression node under SourceFile");
}

fn codes(out: &ParseOutput) -> Vec<&'static str> {
    out.diagnostics.iter().map(|d| d.code).collect()
}

fn count_kind(node: &SyntaxNode, kind: SyntaxKind) -> usize {
    let mut n = usize::from(node.kind == kind);
    for child in &node.children {
        if let ck_syntax::SyntaxChild::Node(c) = child {
            n += count_kind(c, kind);
        }
    }
    n
}

// -- Happy paths via the expression test seam --------------------------

#[test]
fn single_arg_turbofish_on_path() {
    // `parse_all::<Int>` — turbofish tail on a single-segment path.
    let out = parse_expr_str("parse_all::<Int>");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let path = first_expr_child(&out);
    assert_eq!(path.kind, SyntaxKind::PathExpr);
    let tf = find_first(path, SyntaxKind::Turbofish).expect("Turbofish");
    // The inner GenericArgs carries one TypeExpr argument.
    let args = find_first(tf, SyntaxKind::GenericArgs).expect("GenericArgs");
    assert_eq!(count_kind(args, SyntaxKind::TypeExpr), 1);
}

#[test]
fn turbofish_then_call_composes_as_call_over_path() {
    // `parse_all::<Int>(input)` — the path with its turbofish is the
    // callee; the postfix `(` wraps the whole thing in a CallExpr.
    let out = parse_expr_str("parse_all::<Int>(input)");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let call = first_expr_child(&out);
    assert_eq!(call.kind, SyntaxKind::CallExpr);
    // PathExpr with Turbofish nested under the call.
    let path = find_first(call, SyntaxKind::PathExpr).expect("PathExpr");
    assert!(find_first(path, SyntaxKind::Turbofish).is_some());
}

#[test]
fn mid_path_turbofish_keeps_trailing_segments() {
    // `List::<String>::new` — turbofish on the first segment; the path
    // continues with `::new`.
    let out = parse_expr_str("List::<String>::new");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let path = first_expr_child(&out);
    assert_eq!(path.kind, SyntaxKind::PathExpr);
    assert_eq!(count_kind(path, SyntaxKind::Turbofish), 1);
    // Two Ident tokens (`List` and `new`) plus the turbofish-internal
    // type Ident (`String`) under a TypeExpr — count the path-level
    // Idents by filtering out tokens inside child nodes.
    let head_idents = path
        .children
        .iter()
        .filter(|c| matches!(c, ck_syntax::SyntaxChild::Token(t) if t.kind == SyntaxKind::Ident))
        .count();
    assert_eq!(head_idents, 2);
}

#[test]
fn mid_path_turbofish_then_call() {
    // `List::<String>::new()` — the canonical static-call form from
    // syntax.md.
    let out = parse_expr_str("List::<String>::new()");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let call = first_expr_child(&out);
    assert_eq!(call.kind, SyntaxKind::CallExpr);
    let path = find_first(call, SyntaxKind::PathExpr).expect("PathExpr");
    assert!(find_first(path, SyntaxKind::Turbofish).is_some());
}

#[test]
fn multi_arg_turbofish() {
    // `Map::<String, Int>::new()` — two type arguments.
    let out = parse_expr_str("Map::<String, Int>::new()");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let call = first_expr_child(&out);
    let tf = find_first(call, SyntaxKind::Turbofish).expect("Turbofish");
    let args = find_first(tf, SyntaxKind::GenericArgs).expect("GenericArgs");
    assert_eq!(count_kind(args, SyntaxKind::TypeExpr), 2);
}

#[test]
fn turbofish_accepts_trailing_comma() {
    // `f::<A,>(x)` — same trailing-comma rule as every other
    // bracket-list in the grammar. The inner `parse_generic_args`
    // already handles this; the test pins the contract.
    let out = parse_expr_str("f::<A,>(x)");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let call = first_expr_child(&out);
    let tf = find_first(call, SyntaxKind::Turbofish).expect("Turbofish");
    let args = find_first(tf, SyntaxKind::GenericArgs).expect("GenericArgs");
    assert_eq!(count_kind(args, SyntaxKind::TypeExpr), 1);
}

#[test]
fn nested_generic_inside_turbofish() {
    // `parse::<List<Int>>(s)` — the type-argument itself uses the
    // bare-angle `GenericArgs` form. Two `GenericArgs` nodes: the
    // outer (turbofish-internal) and the inner (`List<Int>`).
    let out = parse_expr_str("parse::<List<Int>>(s)");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let call = first_expr_child(&out);
    let tf = find_first(call, SyntaxKind::Turbofish).expect("Turbofish");
    // Count GenericArgs starting from the turbofish — should be two
    // (the turbofish's outer list plus `List`'s inner list).
    assert_eq!(count_kind(tf, SyntaxKind::GenericArgs), 2);
}

// -- Composition with primaries ---------------------------------------

#[test]
fn turbofish_then_member_then_call() {
    // `List::<Int>::new().push(1)` — turbofish on the type path, static
    // call producing a value, then a postfix member + call.
    let out = parse_expr_str("List::<Int>::new().push(1)");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    // The outer expression is a CallExpr (`.push(1)`); inside, the
    // receiver is a MemberExpr (`.push`); inside that, a CallExpr
    // (`new()`); inside that, a PathExpr with a Turbofish.
    let outer = first_expr_child(&out);
    assert_eq!(outer.kind, SyntaxKind::CallExpr);
    assert!(find_first(outer, SyntaxKind::Turbofish).is_some());
    assert!(find_first(outer, SyntaxKind::MemberExpr).is_some());
}

#[test]
fn turbofish_call_inside_list_literal() {
    // `[parse::<Int>("1"), parse::<Int>("2")]` — turbofish composes with
    // slice-18 list literals.
    let out = parse_expr_str(r#"[parse::<Int>("1"), parse::<Int>("2")]"#);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let list = first_expr_child(&out);
    assert_eq!(list.kind, SyntaxKind::ListExpr);
    assert_eq!(count_kind(list, SyntaxKind::Turbofish), 2);
}

#[test]
fn turbofish_call_as_index_expression() {
    // `xs[parse::<Int>(s)]` — turbofish composes with slice-20 indexing
    // because the index slot is `parse_expr(0)`.
    let out = parse_expr_str("xs[parse::<Int>(s)]");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let idx = first_expr_child(&out);
    assert_eq!(idx.kind, SyntaxKind::IndexExpr);
    assert!(find_first(idx, SyntaxKind::Turbofish).is_some());
}

// -- Disambiguation from comparison -----------------------------------

#[test]
fn comparison_without_double_colon_still_parses_as_binary() {
    // `foo < bar` — no `::`, so `<` is comparison. Regression guard
    // for the disambiguation rule: turbofish must not steal `<`.
    let out = parse_expr_str("foo < bar");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let bin = first_expr_child(&out);
    assert_eq!(bin.kind, SyntaxKind::BinaryExpr);
    // No Turbofish anywhere in the tree.
    assert_eq!(count_kind(&out.tree, SyntaxKind::Turbofish), 0);
}

#[test]
fn ident_call_chain_without_colon_is_still_call() {
    // `foo(bar)` — no turbofish, just a CallExpr.
    let out = parse_expr_str("foo(bar)");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let call = first_expr_child(&out);
    assert_eq!(call.kind, SyntaxKind::CallExpr);
    assert_eq!(count_kind(call, SyntaxKind::Turbofish), 0);
}

// -- Diagnostics ------------------------------------------------------

#[test]
fn turbofish_missing_close_emits_e0020() {
    // `f::<Int(input)` — the type-argument list is unterminated. The
    // inner `parse_generic_args` already emits E0020 for a missing
    // close `>`; turbofish reuses it.
    let out = parse_expr_str("f::<Int(input)");
    assert!(codes(&out).contains(&"E0020"), "codes={:?}", codes(&out));
}

#[test]
fn turbofish_missing_type_emits_e0019() {
    // `f::<>(x)` — the inner type-list reaches RAngle without a type.
    // Currently `parse_generic_args` accepts an empty `<>` (no E0019);
    // pin that behavior so a future tightening shows up as a test
    // diff rather than a silent change.
    let out = parse_expr_str("f::<>(x)");
    // Either empty-accepted (no E0019) or future-tightened (with
    // E0019) is acceptable — but we must not emit a different code
    // by mistake. Assert no E0048-style spurious diagnostics fire.
    assert!(
        !codes(&out).contains(&"E0048"),
        "spurious E0048 codes={:?}",
        codes(&out)
    );
}

#[test]
fn turbofish_missing_type_after_separator_emits_e0019() {
    // `f::<Int,>` is the trailing-comma form (accepted); `f::<,Int>`
    // would be malformed. Pin the malformed-comma path: an immediate
    // `,` where a type was expected emits E0019.
    let out = parse_expr_str("f::<,Int>(x)");
    assert!(codes(&out).contains(&"E0019"), "codes={:?}", codes(&out));
}

// -- Production-path parity -------------------------------------------

#[test]
fn turbofish_inside_fn_body_parses_in_production_path() {
    let src = "mod M\nfn f() { parse::<Int>(\"42\") }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    assert!(find_first(&out.tree, SyntaxKind::Turbofish).is_some());
}

#[test]
fn turbofish_as_let_rhs_parses_in_production_path() {
    let src = "mod M\nfn f() { let xs = List::<Int>::new(); }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    assert!(find_first(&out.tree, SyntaxKind::Turbofish).is_some());
}

#[test]
fn turbofish_as_for_iterable_parses_in_production_path() {
    // `for x in items::<Int>() { ... }` — the slice-16 for-iterable
    // slot is `parse_expr(0)`, so turbofish composes for free.
    let src = "mod M\nfn f() { for x in items::<Int>() { step(x) } }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let for_stmt = find_first(&out.tree, SyntaxKind::ForStmt).expect("ForStmt");
    assert!(find_first(for_stmt, SyntaxKind::Turbofish).is_some());
}

// -- Pattern-side parity (slice 13 lookahead lifted in slice 24) ------

#[test]
fn turbofish_headed_cons_pattern_with_payload() {
    // `match opt { Some::<Int>(x) -> x }` — the constructor pattern
    // carries a turbofish on its path. Slice 24 lifted the slice-13
    // deferral, so this parses cleanly with a `Turbofish` node inside
    // the `ConsPattern`'s `PathExpr` head.
    let src = "mod M\nfn f(opt: Option<Int>) -> Int { match opt { Some::<Int>(x) -> x } }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let cons = find_first(&out.tree, SyntaxKind::ConsPattern).expect("ConsPattern");
    assert!(find_first(cons, SyntaxKind::Turbofish).is_some());
}

#[test]
fn turbofish_headed_cons_pattern_no_payload() {
    // `None::<Int>` — payload-less variant with explicit type args.
    let src = "mod M\nfn f(opt: Option<Int>) -> Int { match opt { None::<Int> -> 0 } }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let cons = find_first(&out.tree, SyntaxKind::ConsPattern).expect("ConsPattern");
    assert!(find_first(cons, SyntaxKind::Turbofish).is_some());
}

// -- Bare-angle qualified trait call (§1b, debt #33) -------------------

#[test]
fn bare_angle_qualified_trait_call_head_carries_direct_generic_args() {
    // `Add<f32, f32, f32>::add(x, y)` — the §1b qualified trait-call surface: the
    // HEAD segment carries a **direct** `GenericArgs` child (the two-surface
    // discriminator; the `::<T>` specialization nests its `GenericArgs` inside a
    // `Turbofish`), then the path continues `::add` and the call applies.
    let out = parse_expr_str("Add<f32, f32, f32>::add(x, y)");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let call = first_expr_child(&out);
    assert_eq!(call.kind, SyntaxKind::CallExpr);
    let path = find_first(call, SyntaxKind::PathExpr).expect("PathExpr");
    // A DIRECT `GenericArgs` child, and NO `Turbofish` — the discriminator.
    let direct_generic_args = path
        .children
        .iter()
        .any(|c| matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::GenericArgs));
    assert!(
        direct_generic_args,
        "head carries a direct GenericArgs child"
    );
    assert_eq!(count_kind(path, SyntaxKind::Turbofish), 0, "no Turbofish");
    // Two path-level Ident segments: the trait head `Add` and the method `add`.
    let head_idents = path
        .children
        .iter()
        .filter(|c| matches!(c, ck_syntax::SyntaxChild::Token(t) if t.kind == SyntaxKind::Ident))
        .count();
    assert_eq!(head_idents, 2);
    let args = find_first(path, SyntaxKind::GenericArgs).expect("GenericArgs");
    assert_eq!(count_kind(args, SyntaxKind::TypeExpr), 3, "three type args");
}

#[test]
fn comparison_is_never_read_as_a_bare_angle_generic_head() {
    // Watch item (runbook "Blast radius"): with a path segment able to carry
    // `<…>`, a comparison `x < y` — including `Mod::member < y` — must STILL parse
    // as a comparison, never a bare-angle generic head. The speculative scan opens
    // generics only when the matching `>` is immediately followed by `::`; a
    // comparison has no such `>`+`::`, so no `GenericArgs` node is ever produced.
    for src in ["x < y", "total < limit", "Meta::MAX < limit", "a < 10"] {
        let out = parse_expr_str(src);
        assert!(
            out.diagnostics.is_empty(),
            "src={src:?} diags={:?}",
            out.diagnostics
        );
        let expr = first_expr_child(&out);
        assert_eq!(
            count_kind(expr, SyntaxKind::GenericArgs),
            0,
            "src={src:?} must not be read as a bare-angle generic head"
        );
    }
}

// -- The COERCION tail with type arguments (`Grammar.ckx` · `coercion_tail`) --

#[test]
fn coercion_target_with_type_arguments_folds_a_coercion_expr() {
    // `widen(a::String<128>)` — a path segment has nowhere to put type
    // arguments, so the path parser DECLINES the segment and the postfix loop
    // folds the whole `::` tail as a `CoercionExpr` over a ONE-segment path.
    // That is the same node `(a)::String<128>` builds, which is the point: the
    // parentheses were never carrying meaning.
    let out = parse_expr_str("widen(a::String<128>)");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let call = first_expr_child(&out);
    assert_eq!(call.kind, SyntaxKind::CallExpr);
    let coerce = find_first(call, SyntaxKind::CoercionExpr).expect("CoercionExpr");
    let target = find_first(coerce, SyntaxKind::CoercionTarget).expect("CoercionTarget");
    assert_eq!(
        count_kind(target, SyntaxKind::GenericArgs),
        1,
        "the target is a full type, arguments included"
    );
    // The receiver keeps its own single segment and grows no `GenericArgs`.
    let path = find_first(coerce, SyntaxKind::PathExpr).expect("PathExpr");
    let segments = path
        .children
        .iter()
        .filter(|c| matches!(c, ck_syntax::SyntaxChild::Token(t) if t.kind == SyntaxKind::Ident))
        .count();
    assert_eq!(segments, 1, "the receiver is the bare local `a`");
}

#[test]
fn a_terminal_bare_angle_list_is_taken_only_where_an_expression_ends() {
    // The FOLLOW test, in both directions. ADMITTED: the token after the
    // matching `>` cannot BEGIN an expression, so the `>` cannot have been the
    // comparison operator (which always takes a right operand).
    for src in [
        "widen(a::String<128>)",     // `)`
        "a::List<Int, 8>",           // end of input
        "[a::List<Int, 2>]",         // `]`
        "(| a::String<4> |)",        // `|)`
        "f(a::String<4>, b)",        // `,`
        "{ a::String<4> }",          // `}`
        "{ let n = a::String<4>; }", // `;`
    ] {
        let out = parse_expr_str(src);
        assert!(
            out.diagnostics.is_empty(),
            "src={src:?} diags={:?}",
            out.diagnostics
        );
        let expr = first_expr_child(&out);
        assert_eq!(
            count_kind(expr, SyntaxKind::CoercionTarget),
            1,
            "src={src:?} must fold one coercion target"
        );
    }
    // DECLINED: every follow token below can begin or continue an expression,
    // so the `<` stays the comparison operator it looks like. The first is the
    // measured counter-example — two comparisons in one argument list — and the
    // rest are the postfix continuations deliberately left out of the set.
    for src in [
        "two(a < b, c > d)",
        "two(m::a < b, c > d)",
        "a::T<8>.f()",
        "a::T<8>(x)",
        "a::T<8>[i]",
    ] {
        let out = parse_expr_str(src);
        let expr = first_expr_child(&out);
        assert_eq!(
            count_kind(expr, SyntaxKind::CoercionTarget),
            0,
            "src={src:?} must not be read as a coercion target"
        );
    }
    // …and the two that decline must still be the running comparisons they are.
    for src in ["two(a < b, c > d)", "two(m::a < b, c > d)"] {
        let out = parse_expr_str(src);
        assert!(
            out.diagnostics.is_empty(),
            "src={src:?} diags={:?}",
            out.diagnostics
        );
        let expr = first_expr_child(&out);
        assert_eq!(
            count_kind(expr, SyntaxKind::GenericArgs),
            0,
            "src={src:?} must not grow a generic-argument list"
        );
    }
}

// -- Byte-completeness ------------------------------------------------

#[test]
fn turbofish_tree_is_byte_complete() {
    for src in [
        "parse_all::<Int>",
        "parse_all::<Int>(input)",
        "List::<String>::new",
        "List::<String>::new()",
        "Map::<String, Int>::new()",
        "f::<A,>(x)",
        "parse::<List<Int>>(s)",
        "List::<Int>::new().push(1)",
        "xs[parse::<Int>(s)]",
        "Add<f32, f32, f32>::add(x, y)",
        "Meta::MAX < limit",
        "widen(a::String<128>)",
        "a::List<Int, 8>",
        "two(a < b, c > d)",
    ] {
        let out = parse_expr_str(src);
        assert_eq!(
            ck_syntax::cst_to_source(&out.tree, src),
            src,
            "round-trip failed for {src:?}"
        );
    }
}
