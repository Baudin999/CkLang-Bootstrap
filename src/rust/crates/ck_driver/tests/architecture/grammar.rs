//! **G1 / G2 — the closed DSL form-set pins** (`plan_grammar.md` §2b).
//!
//! Both DSLs the front end is meant to be generic over declare a CLOSED set of
//! forms: `LiteralDSL.ck`'s `data Form` (the bounded-regular set the lexer
//! implements) and `Grammar.ckx`'s `data GForm` (the bounded-CF set the parser
//! engine will implement — that set plus exactly two powers, `Ref` and `Alt`).
//! "Closed" is only a claim until something fails when the set moves, and until
//! this module landed nothing did: `architecture/literals.rs` pins the *absence
//! of name-keyed branches* in the front-end crates, which is a different rule
//! (`plan_grammar.md` §2b: "IST: no such pin exists yet for either DSL").
//!
//! So: the expected variants live here as constants, and adding, removing or
//! renaming one in the `.ck`/`.ckx` source fails until this file is edited in
//! the same commit. That is the point — a new grammar form is a variant in the
//! CkLang content **and** a new arm in the generic Rust engine, and neither may
//! drift ahead of the other.
//!
//! Red-proof: appending a variant to `data GForm` in `Grammar.ckx` makes G1
//! fail naming it; removing it restores green. Same for G2 over `data Form`,
//! `data Marker` and the `CharClass` const set in `LiteralDSL.ck`.

use super::grammar_dsl::{const_names_of_type, data_variants, productions, stdlib_unit, terminals};

// -- G1: `Grammar.ckx` ---------------------------------------------------------

/// The closed bounded-CF form set (`plan_grammar.md` §2b). `Ref` and `Alt` are
/// the two powers `LiteralDSL.ck:15-19` deferred to this rung; everything else
/// is the lexer's set one level up. There is no unbounded `*`.
const GFORM_FORMS: &[&str] = &[
    "Tok",   // one lexer token, by exact spelling
    "Class", // one token class
    "Seq",   // juxtaposition, in order
    "Alt",   // ORDERED alternation, first arm wins          <- added power
    "Rep",   // p{k,m} — bounded repetition
    "Sep",   // p sep '…' max N — a bounded SEPARATED list
    "Opt",   // p?
    "Ref",   // reference to a named production              <- added power
    "Cap",   // <name: p> — named capture
];

/// The closed token-class set — the parser's sibling of `LiteralDSL.ck`'s six
/// character classes. A class matches ONE lexer token; there are no
/// user-defined classes, because a user-defined class would unbound the DSL.
///
/// `Glyph` is the class whose MEMBERSHIP lives in another content unit
/// (`Operators.ck`), the way `ClaimedLit`'s lives in `Types.ck`'s `Literal<T>`
/// claims. Naming the class rather than its members is what keeps declaring an
/// operator a one-file change.
const GRAMMAR_TOKEN_CLASSES: &[&str] = &[
    "Ident",
    "IntLit",
    "FloatLit",
    "StrLit",
    "CharLit",
    "PatternLit",
    "ClaimedLit",
    "Glyph",
];

/// The TERMINAL layer — one declaration per token class, in the class's surface
/// spelling. Pinned beside the class set because the two are one fact read from
/// two shapes, and a terminal that quietly disappeared would take its
/// corpus-seeded width out of the ratchet.
const GRAMMAR_TERMINALS: &[&str] = &[
    "ident",
    "int_lit",
    "float_lit",
    "str_lit",
    "char_lit",
    "pattern_lit",
    "claimed_lit",
    "glyph",
];

/// The productions `Grammar.ckx` declares. Pinned for the same reason the form
/// set is: the Stage-1 harness measures a corpus maximum per production, and a
/// production that appears or disappears without the harness learning about it
/// would take its bound out of the ratchet unnoticed.
///
/// The order is the file's: start symbol, the declaration forms, the type rung,
/// then the statement rung.
const GRAMMAR_PRODUCTIONS: &[&str] = &[
    // the start symbol and the top-level alternation
    "source_file",
    "decl",
    "module_header",
    "provides_clause",
    // the type rung
    "type_expr",
    "type_atom",
    "type_path",
    "type_args",
    "generic_arg",
    "generic_value",
    "generic_atom",
    "fn_ty",
    "named_tuple_ty",
    "tuple_field",
    "generic_param",
    "generic_params",
    "return_ty",
    "field",
    "attr",
    "attr_block",
    // the declaration forms
    "record_decl",
    "composes_clause",
    "variant",
    "data_decl",
    "newtype_body",
    "newtype_decl",
    "type_alias",
    "const_decl",
    "rec_marker",
    "effect_clause",
    "where_pred",
    "where_clause",
    "floor_body",
    "fn_body",
    "fn_decl",
    "trait_const",
    "trait_member",
    "trait_decl",
    "impl_const",
    "impl_member",
    "impl_decl",
    "effect_member",
    "effect_decl",
    "concurrency_clause",
    "receive_slot",
    "actor_member",
    "actor_decl",
    "test_decl",
    "seed_fn",
    "state_field",
    "state_block",
    "test_member",
    "test_block",
    "operator_decl",
    // the statement rung
    "block",
    "stmt",
    "let_stmt",
    "defer_stmt",
    "return_stmt",
    "trap_stmt",
    "while_stmt",
    "for_stmt",
    "else_if",
    "else_block",
    "if_expr",
    "when_guard",
    "match_arm_body",
    "match_arm",
    "match_expr",
    // the expression rung — declared here, entered from `expr` (Stage 5)
    "literal",
    "list_lit",
    "tuple_lit",
    "lambda_expr",
    // the Pratt rung — infix and postfix TAILS, entered by the precedence
    // engine after a left operand, never by a `Ref`
    "with_tail",
    "range_tail",
    "type_test_tail",
    "member_tail",
    "turbofish",
    "coercion_tail",
];

#[test]
fn g1_grammar_form_set_is_closed() {
    let src = stdlib_unit("Grammar.ckx");
    assert_set(
        "Grammar.ckx `data GForm`",
        &data_variants(&src, "GForm"),
        GFORM_FORMS,
    );
    assert_set(
        "Grammar.ckx `data TokenClass`",
        &data_variants(&src, "TokenClass"),
        GRAMMAR_TOKEN_CLASSES,
    );
    let declared: Vec<String> = terminals(&src).into_iter().map(|t| t.name).collect();
    assert_set(
        "Grammar.ckx `const … : Terminal`",
        &declared,
        GRAMMAR_TERMINALS,
    );
    let declared: Vec<String> = productions(&src).into_iter().map(|p| p.name).collect();
    assert_set(
        "Grammar.ckx `const … : Production<…>`",
        &declared,
        GRAMMAR_PRODUCTIONS,
    );
}

// -- G2: `LiteralDSL.ck` -------------------------------------------------------

/// The closed bounded-REGULAR form set (`LiteralDSL.ck:86-96`). No whole-lexeme
/// alternation, no recursion, no unbounded `*` — those are `Grammar.ckx`'s, one
/// rung up, and this pin is what keeps them from leaking down.
const LITERAL_FORMS: &[&str] = &[
    "Class",
    "Char",
    "Seq",
    "Alt",
    "Repeat",
    "Optional",
    "OneOrMore",
    "Capture",
    "Sep",
];

/// The closed built-in character-class set (owner decision 2026-07-11,
/// `LiteralDSL.ck:22-24`). A new class is a `const` there **and** an arm in the
/// engine's `in_class` dispatch; this pin is the half that makes the pair
/// visible.
const LITERAL_CHAR_CLASSES: &[&str] = &["digit", "hex", "alpha", "alnum", "sign", "ws"];

/// The closed marker-position set — where a literal's trigger may sit
/// (`LiteralDSL.ck:34`).
const LITERAL_MARKERS: &[&str] = &["Prefix", "Suffix", "Embedded"];

#[test]
fn g2_literal_dsl_class_and_form_sets_are_closed() {
    let src = stdlib_unit("LiteralDSL.ck");
    assert_set(
        "LiteralDSL.ck `data Form`",
        &data_variants(&src, "Form"),
        LITERAL_FORMS,
    );
    assert_set(
        "LiteralDSL.ck `data Marker`",
        &data_variants(&src, "Marker"),
        LITERAL_MARKERS,
    );
    assert_set(
        "LiteralDSL.ck `const … : CharClass`",
        &const_names_of_type(&src, "CharClass"),
        LITERAL_CHAR_CLASSES,
    );
}

/// Compare a read set against its pin, reporting both directions with the exact
/// edit to make.
fn assert_set(what: &str, actual: &[String], expected: &[&str]) {
    let actual_ref: Vec<&str> = actual.iter().map(String::as_str).collect();
    assert_eq!(
        actual_ref, expected,
        "the closed set {what} moved.\n  in source: {actual_ref:?}\n  pinned:    {expected:?}\n\n\
         A grammar form is CkLang content AND an arm in the generic engine. If \
         this move is intended, edit the constant in \
         `tests/architecture/grammar.rs` in the SAME commit as the engine arm \
         (`plan_grammar.md` §2b); if it is not, revert the source."
    );
}
