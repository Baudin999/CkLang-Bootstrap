//! Slice-17 lambda expression tests.
//!
//! Covers each parameter-arity case, the mandatory parameter type
//! annotation (`docs/syntax.md#lambda-syntax`, locked 2026-05-27), the
//! disambiguation between `LambdaExpr` and `ParenExpr` at a leading `(`,
//! lambda composition with the slice-10 Pratt operators, and the
//! diagnostic codes introduced (E0072..E0074, plus E0112 for a missing
//! annotation). Tests use the slice-10 `#[cfg(test)]` expression seam where
//! the lambda is the standalone primary, and the production-level
//! `parse_str` path where the lambda sits inside a function body — proving
//! both entry points see the same CST shape.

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

fn lambda_param_count(l: &SyntaxNode) -> usize {
    let params = find_first(l, SyntaxKind::LambdaParamList).expect("LambdaParamList");
    params
        .children
        .iter()
        .filter(
            |c| matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::LambdaParam),
        )
        .count()
}

// -- Happy paths via the expression test seam -------------------------

#[test]
fn zero_arg_lambda_parses() {
    let out = parse_expr_str("() => 42");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let l = first_expr_child(&out);
    assert_eq!(l.kind, SyntaxKind::LambdaExpr);
    let params = find_first(l, SyntaxKind::LambdaParamList).expect("LambdaParamList");
    // Zero params: no LambdaParam child.
    assert!(find_first(params, SyntaxKind::LambdaParam).is_none());
    assert!(find_first(l, SyntaxKind::Literal).is_some());
}

#[test]
fn single_param_lambda_parses() {
    let out = parse_expr_str("(x: Int) => x * 2");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let l = first_expr_child(&out);
    assert_eq!(l.kind, SyntaxKind::LambdaExpr);
    assert_eq!(lambda_param_count(l), 1);
    // The mandatory annotation lands as a TypeExpr child of the param.
    let param = find_first(l, SyntaxKind::LambdaParam).expect("LambdaParam");
    assert!(
        find_first(param, SyntaxKind::TypeExpr).is_some(),
        "annotated param should carry a TypeExpr"
    );
    // Body composes with the Pratt operators: `x * 2` is BinaryExpr.
    assert!(find_first(l, SyntaxKind::BinaryExpr).is_some());
}

#[test]
fn multi_param_lambda_parses() {
    let out = parse_expr_str("(x: Int, y: Int) => x + y");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let l = first_expr_child(&out);
    assert_eq!(l.kind, SyntaxKind::LambdaExpr);
    assert_eq!(lambda_param_count(l), 2);
}

#[test]
fn qualified_type_annotation_parses() {
    // A `::`-qualified type in the annotation slot (`Todo::Task`) — the same
    // `parse_type_expr` path every other type position uses, so a multi-
    // segment path is a parse for free. Mirrors the corpus shape
    // `tasks.map((t: Todo::Task) => render(t))`.
    let out = parse_expr_str("(t: Todo::Task) => render(t)");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let l = first_expr_child(&out);
    assert_eq!(l.kind, SyntaxKind::LambdaExpr);
    assert_eq!(lambda_param_count(l), 1);
}

#[test]
fn lambda_with_trailing_comma_parses() {
    // Same trailing-comma convention as record fields / params / data
    // variants — the slice-17 production reuses the eat-comma-then-peek
    // loop, so the trailing form is a one-line addition for free.
    let out = parse_expr_str("(x: Int, y: Int,) => x + y");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let l = first_expr_child(&out);
    assert_eq!(l.kind, SyntaxKind::LambdaExpr);
}

#[test]
fn lambda_with_block_body_parses() {
    // The body slot accepts any expression; a brace-delimited body uses
    // the slice-11 block-as-primary form. The lambda is one CST node;
    // the block is its body child.
    let out = parse_expr_str("(p: Path) => { let bytes = read(p); parse(bytes) }");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let l = first_expr_child(&out);
    assert_eq!(l.kind, SyntaxKind::LambdaExpr);
    assert!(find_first(l, SyntaxKind::Block).is_some());
}

#[test]
fn lambda_body_is_full_expression() {
    // The body uses `parse_expr(0)`, so the entire trailing expression
    // (including method chains, member access, and Pratt-folded binary
    // ops) lives under the lambda — proving the body slot does not
    // accidentally terminate at the first primary.
    let out = parse_expr_str("(x: Int) => x.length() + 1");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let l = first_expr_child(&out);
    assert_eq!(l.kind, SyntaxKind::LambdaExpr);
    assert!(find_first(l, SyntaxKind::CallExpr).is_some());
    assert!(find_first(l, SyntaxKind::BinaryExpr).is_some());
}

#[test]
fn nested_lambda_parses_right_recursively() {
    // `(x: Int) => (y: Int) => x + y` — the inner lambda is the body of the
    // outer one. One mechanism (lambdas-are-primary) covers curry-style
    // composition for free.
    let out = parse_expr_str("(x: Int) => (y: Int) => x + y");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let outer = first_expr_child(&out);
    assert_eq!(outer.kind, SyntaxKind::LambdaExpr);
    // The outer lambda's body is itself a LambdaExpr.
    let inner = outer
        .children
        .iter()
        .find_map(|c| match c {
            ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::LambdaExpr => Some(&**n),
            _ => None,
        })
        .expect("inner LambdaExpr");
    assert!(find_first(inner, SyntaxKind::BinaryExpr).is_some());
}

#[test]
fn lambda_in_call_argument_is_canonical_shape() {
    // The motivating example from `docs/syntax.md#lambda-syntax`:
    // `parts.map((x: Int) => x * 2)`. The outer call is the slice-10 postfix
    // form; its argument is a `LambdaExpr`.
    let out = parse_expr_str("xs.map((x: Int) => x * 2)");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let call = first_expr_child(&out);
    assert_eq!(call.kind, SyntaxKind::CallExpr);
    assert!(find_first(call, SyntaxKind::LambdaExpr).is_some());
}

// -- Disambiguation: `(` opens what? ----------------------------------

#[test]
fn paren_expr_still_parses_without_fat_arrow() {
    // `(x)` with no trailing `=>` must remain a ParenExpr, not a
    // LambdaExpr. The disambiguator's paren-balanced peek looks at the
    // post-`)` token; here it's EOF, not `=>`.
    let out = parse_expr_str("(x)");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let p = first_expr_child(&out);
    assert_eq!(p.kind, SyntaxKind::ParenExpr);
}

#[test]
fn paren_expr_with_binary_inside_does_not_become_lambda() {
    // `(1 + 2)` — the disambiguator scans through the binary operator
    // tokens, finds `)`, sees no trailing `=>`, and parses ParenExpr.
    let out = parse_expr_str("(1 + 2)");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let p = first_expr_child(&out);
    assert_eq!(p.kind, SyntaxKind::ParenExpr);
}

#[test]
fn call_does_not_become_lambda() {
    // `f(x)` — the leading `f` is consumed as the path primary; the `(`
    // is a postfix-call open, never enters parse_primary, so the
    // lambda-vs-paren disambiguator does not fire.
    let out = parse_expr_str("f(x)");
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    let c = first_expr_child(&out);
    assert_eq!(c.kind, SyntaxKind::CallExpr);
}

#[test]
fn unterminated_paren_falls_back_to_paren_expr() {
    // `(x` — the disambiguator's scan hits EOF before finding a matching
    // `)`, returns false, and the paren-expression branch runs its
    // existing E0049 recovery. No lambda-specific code fires.
    let out = parse_expr_str("(x");
    assert!(codes(&out).contains(&"E0049"), "codes={:?}", codes(&out));
    assert!(!codes(&out).iter().any(|c| c.starts_with("E007")));
}

// -- Diagnostics ------------------------------------------------------

#[test]
fn lambda_with_stray_token_in_params_emits_e0074() {
    // `(:) => x` — the leading `:` is not a parameter-start token; the
    // disambiguator still sees a trailing `=>`, so the lambda branch
    // fires. The param loop wraps the stray `:` in an Error node, the
    // following `)` consumes cleanly, and the lambda body still parses.
    let out = parse_expr_str("(:) => x");
    assert!(codes(&out).contains(&"E0074"), "codes={:?}", codes(&out));
    let l = first_expr_child(&out);
    assert_eq!(l.kind, SyntaxKind::LambdaExpr);
}

#[test]
fn lambda_missing_annotation_emits_e0112() {
    // `(x) => x * 2` — a parameter name with no `: TypeExpr`. Lambda
    // parameters are mandatorily annotated (docs/syntax.md#lambda-syntax,
    // locked 2026-05-27), so the missing colon is E0112. Recovery is
    // single-diagnostic: `parse_type_expr` runs only when the colon is
    // present, so no E0019 "expected type" cascades, the param closes
    // binder-only, and the body (`x * 2`) still parses into a LambdaExpr.
    let out = parse_expr_str("(x) => x * 2");
    assert!(codes(&out).contains(&"E0112"), "codes={:?}", codes(&out));
    assert!(
        !codes(&out).contains(&"E0019"),
        "missing annotation should not cascade into E0019; codes={:?}",
        codes(&out)
    );
    let l = first_expr_child(&out);
    assert_eq!(l.kind, SyntaxKind::LambdaExpr);
    assert!(find_first(l, SyntaxKind::BinaryExpr).is_some());
}

#[test]
fn lambda_inside_fn_body_parses_in_production_path() {
    // The production-level entry point (parse_str → parse_block_body →
    // parse_expr → parse_primary → lambda) must agree with the
    // expression-only seam. This catches regressions where the lambda
    // is only wired in one of the two entry points.
    let src = "mod M\nfn f() { let g = (x: Int) => x * 2; g }\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "diags={:?}", out.diagnostics);
    assert!(find_first(&out.tree, SyntaxKind::LambdaExpr).is_some());
}

// -- Byte-completeness ------------------------------------------------

#[test]
fn lambda_tree_is_byte_complete() {
    for src in [
        "() => 42",
        "(x: Int) => x * 2",
        "(x: Int, y: Int) => x + y",
        "(x: Int, y: Int,) => x + y",
        "(p: Path) => { let b = read(p); parse(b) }",
        "(x: Int) => (y: Int) => x + y",
        "(t: Todo::Task) => render(t)",
        "xs.map((x: Int) => x * 2)",
    ] {
        let out = parse_expr_str(src);
        assert_eq!(
            ck_syntax::cst_to_source(&out.tree, src),
            src,
            "round-trip failed for {src:?}"
        );
    }
}
