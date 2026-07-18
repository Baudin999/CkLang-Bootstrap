//! Operator-table property gates (operators B1, `plan_operators.md` §0/§7).
//!
//! These prove the parser holds NO built-in operator: the symbol set comes
//! entirely from the declared table, so deleting a declaration deletes the
//! operator, and a forbidden `associativity` field is a declaration error.

use ck_lex::lex;
use ck_span::FileId;

use crate::{OperatorTable, parse_with_operators};

/// A doctored operator source declaring `*` but NOT `+`.
const NO_PLUS: &str = "mod Operators\n\
operator infix * {\n\
   precedence: 10,\n\
   trait: Mul<A, B, R>,\n\
} (a: A, b: B) -> R = trait.mul(a, b)\n";

fn parse_expr_body(operators: &OperatorTable, expr: &str) -> crate::ParseOutput {
    let src = format!("mod M\n\nfn f() -> Int = {expr}\n");
    parse_with_operators(FileId(0), lex(FileId(0), &src), operators)
}

#[test]
fn deleting_the_plus_declaration_makes_1_plus_2_a_parse_error() {
    // The direct proof of §0: remove `+` from the operator table and `1 + 2`
    // no longer parses — the compiler holds no built-in `+`. With `+` absent,
    // the Pratt loop cannot fold it, so `+ 2` is stranded and diagnoses.
    let (table, settle_diags) = OperatorTable::from_source(FileId(0), NO_PLUS);
    assert!(settle_diags.is_empty(), "doctored table: {settle_diags:?}");
    assert!(table.infix_prec(ck_lex::SyntaxKind::Plus).is_none());

    let out = parse_expr_body(&table, "1 + 2");
    assert!(
        !out.diagnostics.is_empty(),
        "with `+` deleted, `1 + 2` must be a parse error"
    );

    // Control: an operator the doctored table DOES declare still parses clean.
    let ok = parse_expr_body(&table, "1 * 2");
    assert!(
        ok.diagnostics.is_empty(),
        "`*` is declared: {:?}",
        ok.diagnostics
    );
}

#[test]
fn the_standard_table_parses_1_plus_2_cleanly() {
    // The complement: the bundled `Operators.ck` DOES declare `+`, so the same
    // expression parses with no diagnostics — the difference is the table, not
    // the parser.
    let out = parse_expr_body(crate::standard_operator_table(), "1 + 2");
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
}

#[test]
fn an_associativity_field_is_a_declaration_error() {
    // No associativity is universal (§2): an operator declares `precedence`
    // only. A `associativity` field is E0135 at settle time.
    let src = "mod Operators\n\
operator infix + {\n\
   precedence: 9,\n\
   associativity: left,\n\
   trait: Add<A, B, R>,\n\
} (a: A, b: B) -> R = trait.add(a, b)\n";
    let (_table, diags) = OperatorTable::from_source(FileId(0), src);
    assert!(
        diags.iter().any(|d| d.code == "E0135"),
        "expected the no-associativity declaration error E0135, got {diags:?}"
    );
}
