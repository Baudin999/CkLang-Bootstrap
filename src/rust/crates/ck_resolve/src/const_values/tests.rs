//! The fold's **frame gate**: exactly which initializers settle to a number
//! and which do not. Every arm here is a law a size position depends on —
//! a const that folds may spell a `List<byte, N>` bound or a `while<N>`
//! count, and one that does not must stay absent so the reader refuses
//! rather than guessing.

use ck_hir::{ConstScalar, Interner, ItemRef};
use ck_lex::lex;
use ck_parser::parse;
use ck_span::FileId;
use ck_syntax::SyntaxNode;

use crate::{FileRole, ModuleFile, link_project};

/// Link one page and return `(the value of each named const, interner)`.
/// The fold runs inside `link_project`, so this exercises the real seam.
fn folded(src: &str, names: &[&str]) -> Vec<Option<ConstScalar>> {
    let tree: SyntaxNode = parse(FileId(0), lex(FileId(0), src)).tree;
    let mut interner = Interner::new();
    let linked = link_project(
        [ModuleFile {
            tree: &tree,
            src,
            role: FileRole::Impl,
        }],
        &mut interner,
    );
    let (module, _) = linked.modules.iter().next().expect("one module");
    names
        .iter()
        .map(|name| {
            let sym = interner.intern(name);
            let entry = linked
                .modules
                .scope(module)
                .expect("scope")
                .lookup(sym)
                .expect("declared const");
            let ItemRef::Const(id) = entry.item else {
                panic!("`{name}` is not a const");
            };
            interner.const_value(id)
        })
        .collect()
}

#[test]
fn a_literal_initializer_folds() {
    assert_eq!(
        folded("mod M\nconst N: Int = 4096;\n", &["N"]),
        vec![Some(ConstScalar::Int(4096))]
    );
}

#[test]
fn a_string_initializer_folds_to_its_decoded_bytes() {
    // `project.ck`'s `const name: String = "…"` is the most common const
    // the language has, and until 2026-08-18 it lowered only because
    // nothing read it (`tests/capability/module_const_string_is_read`).
    assert_eq!(
        folded("mod M\nconst TAG: String = \"ab\";\n", &["TAG"]),
        vec![Some(ConstScalar::Str("ab".into()))]
    );
}

#[test]
fn a_string_initializer_folds_its_escapes_not_its_spelling() {
    // The bytes the registry carries are the bytes codegen emits, because
    // both sides read `ck_hir::decode_str_literal`. A six-character source
    // spelling is four bytes of rodata.
    assert_eq!(
        folded("mod M\nconst NL: String = \"a\\nb\\t\";\n", &["NL"]),
        vec![Some(ConstScalar::Str("a\nb\t".into()))]
    );
}

#[test]
fn parenthesized_arithmetic_over_other_consts_folds() {
    // The whole point of the table: `WINDOW` is a derivation, and a size
    // slot may be spelled by it instead of by a hand-copied 4607.
    let out = folded(
        "mod M\nconst PAGE: Int = 4096;\nconst LEXEME: Int = 512;\n\
         const WINDOW: Int = (PAGE - 1) + LEXEME;\n",
        &["WINDOW"],
    );
    assert_eq!(out, vec![Some(ConstScalar::Int(4607))]);
}

#[test]
fn a_forward_reference_folds_regardless_of_declaration_order() {
    // The fold runs after every scope exists, so `A` may name `B` even
    // though `B` is declared below it.
    let out = folded(
        "mod M\nconst A: Int = B * 2;\nconst B: Int = 21;\n",
        &["A", "B"],
    );
    assert_eq!(
        out,
        vec![Some(ConstScalar::Int(42)), Some(ConstScalar::Int(21))]
    );
}

#[test]
fn each_of_the_five_integer_operators_folds() {
    let out = folded(
        "mod M\nconst A: Int = 7 + 2;\nconst B: Int = 7 - 2;\nconst C: Int = 7 * 2;\n\
         const D: Int = 7 / 2;\nconst E: Int = 7 % 2;\n",
        &["A", "B", "C", "D", "E"],
    );
    assert_eq!(
        out,
        vec![
            Some(ConstScalar::Int(9)),
            Some(ConstScalar::Int(5)),
            Some(ConstScalar::Int(14)),
            Some(ConstScalar::Int(3)),
            Some(ConstScalar::Int(1)),
        ],
        "operand order is not commutative for `-` / `/` / `%`",
    );
}

#[test]
fn a_bool_literal_folds_and_is_not_an_integer() {
    // A boolean is a compile-time value but names no size: `const_int`
    // must refuse it so a `while<FLAG>` cannot become `while<1>`.
    let tree: SyntaxNode = parse(
        FileId(0),
        lex(FileId(0), "mod M\nconst FLAG: Bool = true;\n"),
    )
    .tree;
    let src = "mod M\nconst FLAG: Bool = true;\n";
    let mut interner = Interner::new();
    let linked = link_project(
        [ModuleFile {
            tree: &tree,
            src,
            role: FileRole::Impl,
        }],
        &mut interner,
    );
    let (module, _) = linked.modules.iter().next().expect("one module");
    let sym = interner.intern("FLAG");
    let ItemRef::Const(id) = linked
        .modules
        .scope(module)
        .expect("scope")
        .lookup(sym)
        .expect("declared")
        .item
    else {
        panic!("not a const");
    };
    assert_eq!(interner.const_value(id), Some(ConstScalar::Bool(true)));
    assert_eq!(interner.const_int(id), None, "a boolean names no size");
}

#[test]
fn a_comparison_is_outside_the_frame() {
    // The frame's outer edge, pinned by
    // `tests/capability/bool_const_comparison_initializer_refuses_at_reference`.
    assert_eq!(
        folded("mod M\nconst A: Bool = 1 < 2;\n", &["A"]),
        vec![None]
    );
}

#[test]
fn a_reference_cycle_folds_to_nothing() {
    assert_eq!(
        folded("mod M\nconst A: Int = B;\nconst B: Int = A;\n", &["A", "B"]),
        vec![None, None]
    );
}

#[test]
fn overflowing_arithmetic_refuses_rather_than_wrapping() {
    let out = folded(
        "mod M\nconst BIG: Int = 9223372036854775807;\nconst OVER: Int = BIG + 1;\n",
        &["OVER"],
    );
    assert_eq!(out, vec![None], "checked arithmetic, never a wrap");
}

#[test]
fn a_negation_folds_and_negating_the_minimum_refuses() {
    // `-1` is as known as `258` (owner ruling 2026-09-29), and the
    // negation is CHECKED: `-(i64::MIN)` has no `i64` answer.
    let out = folded(
        "mod M\nconst A: Int = -1;\nconst B: Int = -(2 - 5);\n\
         const MIN: Int = -9223372036854775807 - 1;\nconst C: Int = -MIN;\n",
        &["A", "B", "MIN", "C"],
    );
    assert_eq!(
        out,
        vec![
            Some(ConstScalar::Int(-1)),
            Some(ConstScalar::Int(3)),
            Some(ConstScalar::Int(i64::MIN)),
            None,
        ],
    );
}

#[test]
fn division_by_zero_refuses() {
    assert_eq!(folded("mod M\nconst A: Int = 1 / 0;\n", &["A"]), vec![None]);
}

#[test]
fn an_initializer_outside_the_frame_stays_out_of_the_table() {
    // A list is the other half of every `project.ck` and is NOT foldable:
    // the frame carries values whose immediate is a fixed number of words,
    // and absence here is what a reader turns into a spanned refusal.
    // (This test read `const S: String = "hi"` until 2026-08-18, when a
    // `String` const became readable — see
    // `tests/capability/module_const_string_is_read`.)
    assert_eq!(
        folded("mod M\nconst DEPS: List<String> = [];\n", &["DEPS"]),
        vec![None]
    );
}
