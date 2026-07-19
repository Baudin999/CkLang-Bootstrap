//! O1/O2 — the operator rules (`plan_operators.md` §6.1), error-level like
//! every rule in this harness. The parser holds NO built-in operator: which
//! glyphs are operators, their fixity, and their precedence come entirely from
//! the `Operators.ck` declarations, settled into the `OperatorTable` that feeds
//! the Pratt engine. So:
//!
//!   O1: the hard-coded operator-precedence table is deleted. The functions and
//!       constants that spelled it — `infix_binding_power` / `infix_node_kind`
//!       (the symbol→precedence / symbol→node-kind maps) and the prefix
//!       binding-power constants `NEG_BP` / `BANG_BP` — must never reappear in
//!       any production source. Their return is the compiler re-learning `+`.
//!
//!   O2: the Pratt engine (`ck_parser/src/expr.rs`) names NO glyph operator.
//!       A glyph operator's identity (`Plus`, `Star`, `EqEq`, `AmpAmp`, `<<`,
//!       `>>`, …) reaches the loop only through the table lookup
//!       (`operators.infix_prec` / `prefix_prec`), never a hard-coded
//!       `SyntaxKind::Plus =>`-style match. The WORD/SIGIL grammar tokens that
//!       are deliberately NOT operators — `and`/`or`/`is`/`not`/`with` and the
//!       `..`/`..=` range sigil — stay parser mechanism and are exempt (they
//!       are absent from `Operators.ck` by design; owner boundary ruling). The
//!       structural angle tokens `LAngle`/`RAngle` are exempt too: they spell
//!       generics / turbofish, not comparison, in this file.

use std::fs;
use std::path::PathBuf;

use super::workspace_root;

/// The tokens that spell the deleted hard-coded operator-precedence table (O1).
/// `infix_binding_power` mapped a glyph `SyntaxKind` to its `(l_bp, r_bp)`;
/// `infix_node_kind` mapped it to its wrapper node; `NEG_BP` / `BANG_BP` were
/// the prefix `-` / `!` binding-power constants. None has any legitimate use —
/// their presence *is* the compiler's built-in operator table returning.
const BANNED_OPERATOR_TABLE: &[&str] = &[
    "infix_binding_power",
    "infix_node_kind",
    "NEG_BP",
    "BANG_BP",
];

/// The glyph-operator `SyntaxKind`s that must NOT be named in the Pratt engine
/// (O2). Each is a DECLARED operator (`Operators.ck`), so the engine learns it
/// from the table, never a hard-coded token match. `LAngle` / `RAngle` are
/// absent because they are structural (generics / turbofish) in `expr.rs`; the
/// word/sigil tokens (`And`/`Or`/`Is`/`With`/`Not`/`DotDot`/`DotDotEq`) are
/// absent because they are word-grammar, not operators (owner boundary ruling).
const BANNED_GLYPH_KINDS_IN_PRATT: &[&str] = &[
    "SyntaxKind::Plus",
    "SyntaxKind::Minus",
    "SyntaxKind::Star",
    "SyntaxKind::Slash",
    "SyntaxKind::Percent",
    "SyntaxKind::EqEq",
    "SyntaxKind::BangEq",
    "SyntaxKind::Bang",
    "SyntaxKind::AmpAmp",
    "SyntaxKind::PipePipe",
    "SyntaxKind::LAngleEq",
    "SyntaxKind::RAngleEq",
    "SyntaxKind::Amp",
    "SyntaxKind::Pipe",
    "SyntaxKind::Caret",
    "SyntaxKind::Tilde",
    "SyntaxKind::PlusPlus",
    "SyntaxKind::LAngleAngle",
    "SyntaxKind::RAngleAngle",
];

/// Every production `.rs` file under `crates/*/src` (test trees excluded — a
/// test may still describe the deleted table's absence), as `(path, source)`.
fn all_production_sources() -> Vec<(PathBuf, String)> {
    let crates_dir = workspace_root().join("crates");
    let mut out = Vec::new();
    let mut stack: Vec<PathBuf> = fs::read_dir(&crates_dir)
        .expect("read crates/ dir")
        .flatten()
        .map(|e| e.path().join("src"))
        .filter(|p| p.is_dir())
        .collect();
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).expect("read crate src").flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                let src = fs::read_to_string(&path).expect("read source");
                out.push((path, src));
            }
        }
    }
    out.sort();
    assert!(
        !out.is_empty(),
        "no production sources found under crates/*/src"
    );
    out
}

/// Whether `line` contains `needle` as a whole token — the char after the
/// match must not continue an identifier, so `SyntaxKind::Pipe` does NOT match
/// `SyntaxKind::PipeRParen` / `SyntaxKind::PipePipe` (a real substring hazard).
fn contains_token(line: &str, needle: &str) -> bool {
    let mut from = 0;
    while let Some(rel) = line[from..].find(needle) {
        let end = from + rel + needle.len();
        let next_is_ident = line[end..]
            .chars()
            .next()
            .is_some_and(|c| c.is_alphanumeric() || c == '_');
        if !next_is_ident {
            return true;
        }
        from = end;
    }
    false
}

/// `path:line` for every non-comment production line naming a banned token
/// (whole-token). Comments may cite a deleted construct to explain its absence
/// (this harness does), so comment lines are skipped — the rule bans CODE.
fn banned_in(sources: &[(PathBuf, String)], banned: &[&str]) -> Vec<String> {
    let mut violations = Vec::new();
    for (path, src) in sources {
        for (i, line) in src.lines().enumerate() {
            if line.trim_start().starts_with("//") {
                continue;
            }
            for needle in banned {
                if contains_token(line, needle) {
                    violations.push(format!("{}:{}: `{needle}`", path.display(), i + 1));
                }
            }
        }
    }
    violations
}

#[test]
fn o1_no_hardcoded_operator_precedence_table() {
    let violations = banned_in(&all_production_sources(), BANNED_OPERATOR_TABLE);
    assert!(
        violations.is_empty(),
        "architectural-rule O1 violated (the hard-coded operator-precedence \
         table reappeared — plan_operators.md §5/§6.1). Operators are declared \
         in `Operators.ck` and settled into the `OperatorTable`; the parser \
         holds no built-in `+`:\n  - {}",
        violations.join("\n  - ")
    );
}

/// The HIR/Floor operator-enum tokens (O3). Since operators B2 there is NO
/// `BinOp` / `UnOp` enum anywhere: every arithmetic / comparison / bitwise
/// operator is a `MethodCall` (trait dispatch → `Floor.*`), `&&` / `||` an
/// `ExprKind::ShortCircuit`, and the type-algebra words an `ExprKind::TypeLogic`
/// / `TypeNeg`. A surviving `BinOp` / `UnOp` — the enum, an arm, a re-export —
/// is the compiler re-learning a built-in operator set. `ScalarBinOp` (the
/// primitive-tier `Floor` op tag, still live) is NOT banned: it is a different
/// whole token, and the both-boundary check below never matches it.
const BANNED_OP_ENUMS: &[&str] = &["BinOp", "UnOp"];

/// Whether `line` names `needle` as a WHOLE identifier token — both the char
/// before AND after must not continue an identifier. Stricter than
/// [`contains_token`] (which guards only the right edge), so `ScalarBinOp` does
/// NOT match `BinOp` (the `r` before it is an ident char). Required for O3,
/// whose needles are identifier SUFFIXES of live tokens.
fn contains_whole_word(line: &str, needle: &str) -> bool {
    let mut from = 0;
    while let Some(rel) = line[from..].find(needle) {
        let start = from + rel;
        let end = start + needle.len();
        let prev_is_ident = line[..start]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_alphanumeric() || c == '_');
        let next_is_ident = line[end..]
            .chars()
            .next()
            .is_some_and(|c| c.is_alphanumeric() || c == '_');
        if !prev_is_ident && !next_is_ident {
            return true;
        }
        from = end;
    }
    false
}

#[test]
fn o3_no_binop_or_unop_operator_enum() {
    let mut violations = Vec::new();
    for (path, src) in &all_production_sources() {
        for (i, line) in src.lines().enumerate() {
            if line.trim_start().starts_with("//") {
                continue;
            }
            for needle in BANNED_OP_ENUMS {
                if contains_whole_word(line, needle) {
                    violations.push(format!("{}:{}: `{needle}`", path.display(), i + 1));
                }
            }
        }
    }
    assert!(
        violations.is_empty(),
        "architectural-rule O3 violated (a `BinOp` / `UnOp` operator enum \
         reappeared — plan_operators.md §6.1). Every operator desugars to a \
         `MethodCall` / `ShortCircuit` / `TypeLogic`; there is no operator enum, \
         no arm, no re-export:\n  - {}",
        violations.join("\n  - ")
    );
}

#[test]
fn o2_pratt_engine_names_no_glyph_operator() {
    let expr_rs: Vec<(PathBuf, String)> = all_production_sources()
        .into_iter()
        .filter(|(p, _)| p.ends_with("ck_parser/src/expr.rs"))
        .collect();
    assert_eq!(
        expr_rs.len(),
        1,
        "expected exactly one ck_parser/src/expr.rs; found {}",
        expr_rs.len()
    );
    let violations = banned_in(&expr_rs, BANNED_GLYPH_KINDS_IN_PRATT);
    assert!(
        violations.is_empty(),
        "architectural-rule O2 violated (the Pratt engine names a glyph operator \
         directly — plan_operators.md §6.1). A declared operator's identity and \
         precedence come from the `OperatorTable` (`infix_prec`/`prefix_prec`), \
         never a hard-coded `SyntaxKind::<glyph>` match; the word/sigil grammar \
         (`and`/`or`/`is`/`with`/range) is exempt:\n  - {}",
        violations.join("\n  - ")
    );
}
