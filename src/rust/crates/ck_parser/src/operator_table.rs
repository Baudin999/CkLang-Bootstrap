//! The operator table — the parser's content-driven operator set (operators
//! B1, `plan_operators.md` §0/§5).
//!
//! The parser holds NO built-in operator. Which glyphs are operators, their
//! fixity, and their precedence come entirely from the `operator` declarations
//! in `Operators.ck`; the Pratt engine in `expr.rs` is fed this table exactly
//! as the lexer is fed the literal-claim set. Remove a declaration and its
//! glyph becomes a parse error — the language declares its own syntax.
//!
//! The table is keyed by the glyph's [`SyntaxKind`] (every declared glyph lexes
//! to a single token — `+`→`Plus`, `<<`→`LAngleAngle`, …) and carries only the
//! declared `precedence`; the Pratt binding power is derived from precedence
//! alone in `expr.rs` (no associativity — universal, §2).
//!
//! The default table (`standard_operator_table`) is settled once from the
//! loader-live `tests/corpus/stdlib/Operators.ck`, embedded by `include_str!`
//! so there is a single content source (owner decision). A doctored table for
//! tests is built with [`OperatorTable::from_source`] over a `&str`.

use std::sync::OnceLock;

use ck_diag::Diagnostic;
use ck_lex::SyntaxKind;
use ck_span::FileId;
use ck_syntax::{SyntaxChild, SyntaxNode};

/// Which side of its operands a glyph sits on. Read from the contextual fixity
/// word (`infix` / `prefix` / `postfix`) of an `operator` declaration.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Fixity {
    Infix,
    Prefix,
    Postfix,
}

/// The settled operator set: glyph [`SyntaxKind`] → declared precedence, split
/// by fixity. Cheap to clone (a handful of entries); each parse owns its copy.
#[derive(Clone, Debug, Default)]
pub struct OperatorTable {
    infix: Vec<(SyntaxKind, u8)>,
    prefix: Vec<(SyntaxKind, u8)>,
}

impl OperatorTable {
    /// The empty table — no glyph is an operator. Used to bootstrap the settle:
    /// parsing `Operators.ck` itself needs no operator table because operator
    /// declaration headers use no user operators and the bodies are plain
    /// calls / `if` expressions.
    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    /// The declared precedence of `glyph` when it appears as an **infix**
    /// operator, or `None` if no `operator infix <glyph>` was declared.
    pub(crate) fn infix_prec(&self, glyph: SyntaxKind) -> Option<u8> {
        self.infix
            .iter()
            .find(|(k, _)| *k == glyph)
            .map(|(_, p)| *p)
    }

    /// The declared precedence of `glyph` when it appears as a **prefix**
    /// operator, or `None` if no `operator prefix <glyph>` was declared.
    pub(crate) fn prefix_prec(&self, glyph: SyntaxKind) -> Option<u8> {
        self.prefix
            .iter()
            .find(|(k, _)| *k == glyph)
            .map(|(_, p)| *p)
    }

    /// Settle an operator table from CkLang source (the `operator`
    /// declarations in `src`). Returns the table plus any declaration
    /// diagnostics (a bad fixity word, a forbidden `associativity` field, a
    /// missing/malformed `precedence`). Lexes and parses `src` with an empty
    /// table (the decl grammar is fixed and uses no user operators).
    #[must_use]
    pub fn from_source(file: FileId, src: &str) -> (Self, Vec<Diagnostic>) {
        let lex_out = ck_lex::lex(file, src);
        let parse_out = crate::parse_with_operators(file, lex_out, &Self::empty());
        let mut table = Self::default();
        let mut diagnostics = parse_out.diagnostics;
        for child in &parse_out.tree.children {
            if let SyntaxChild::Node(node) = child
                && node.kind == SyntaxKind::OperatorDecl
            {
                settle_one(node, src, &mut table, &mut diagnostics);
            }
        }
        (table, diagnostics)
    }
}

/// The parser's default operator table, settled once from the loader-live
/// `Operators.ck`. The embedded stdlib table must be clean; a diagnostic here
/// is a bug in the bundled `Operators.ck`, caught by `debug_assert`.
#[must_use]
pub fn standard_operator_table() -> &'static OperatorTable {
    static STD: OnceLock<OperatorTable> = OnceLock::new();
    STD.get_or_init(|| {
        const SRC: &str = include_str!("../../../../../tests/corpus/stdlib/Operators.ck");
        let (table, diagnostics) = OperatorTable::from_source(FileId(0), SRC);
        debug_assert!(
            diagnostics.is_empty(),
            "bundled Operators.ck produced settle diagnostics: {diagnostics:?}"
        );
        table
    })
}

/// Read one `OperatorDecl` node and record its (fixity, glyph, precedence) row.
fn settle_one(
    node: &SyntaxNode,
    src: &str,
    table: &mut OperatorTable,
    diagnostics: &mut Vec<Diagnostic>,
) {
    // Header tokens, in order: `operator`, the fixity `Ident`, then the glyph
    // token. The field block, params, return type, and body are child nodes.
    let mut tokens = node.children.iter().filter_map(|c| match c {
        SyntaxChild::Token(t) if !crate::is_trivia(t.kind) => Some(t),
        _ => None,
    });
    let _operator_kw = tokens.next();
    let Some(fixity_tok) = tokens.next() else {
        return; // recovered/partial decl — parser already diagnosed it.
    };
    let Some(glyph_tok) = tokens.next() else {
        return;
    };
    let fixity = match slice(src, fixity_tok.span) {
        "infix" => Fixity::Infix,
        "prefix" => Fixity::Prefix,
        "postfix" => Fixity::Postfix,
        other => {
            diagnostics.push(Diagnostic::error(
                "E0133",
                format!("operator fixity must be `infix`, `prefix`, or `postfix`, not `{other}`"),
                fixity_tok.span,
            ));
            return;
        }
    };
    let precedence = settle_fields(node, src, diagnostics);
    let Some(precedence) = precedence else {
        return; // a missing/malformed precedence was already diagnosed.
    };
    let row = (glyph_tok.kind, precedence);
    match fixity {
        Fixity::Infix => table.infix.push(row),
        Fixity::Prefix | Fixity::Postfix => table.prefix.push(row),
    }
}

/// Walk an `OperatorDecl`'s `OperatorFieldList`, returning the `precedence`
/// value and rejecting the forbidden `associativity` field (no associativity —
/// universal, `plan_operators.md` §2). A missing `precedence` is an error.
fn settle_fields(node: &SyntaxNode, src: &str, diagnostics: &mut Vec<Diagnostic>) -> Option<u8> {
    let field_list = node.children.iter().find_map(|c| match c {
        SyntaxChild::Node(n) if n.kind == SyntaxKind::OperatorFieldList => Some(n),
        _ => None,
    })?;
    let mut precedence = None;
    for child in &field_list.children {
        let SyntaxChild::Node(field) = child else {
            continue;
        };
        if field.kind != SyntaxKind::OperatorField {
            continue;
        }
        // The label is the field's first non-trivia token — a plain `Ident`
        // (`precedence`) or the `trait` keyword accepted as a contextual label.
        let Some(label_tok) = field.children.iter().find_map(|c| match c {
            SyntaxChild::Token(t) if !crate::is_trivia(t.kind) => Some(t),
            _ => None,
        }) else {
            continue;
        };
        match slice(src, label_tok.span) {
            "precedence" => {
                let int_tok = field.children.iter().find_map(|c| match c {
                    SyntaxChild::Token(t) if t.kind == SyntaxKind::IntLit => Some(t),
                    _ => None,
                });
                match int_tok.and_then(|t| slice(src, t.span).parse::<u8>().ok()) {
                    Some(p) => precedence = Some(p),
                    None => diagnostics.push(Diagnostic::error(
                        "E0134",
                        "operator `precedence` must be an integer literal",
                        field.span,
                    )),
                }
            }
            // `trait:` is the witness parameter — consumed by resolve (B2), not
            // the parse-time table; a bare `trait` field is accepted here.
            "trait" => {}
            // No associativity — universal (§2). `associativity`/`left`/`right`/
            // `none` are declaration errors (owner 2026-07-11).
            "associativity" | "left" | "right" | "none" => diagnostics.push(Diagnostic::error(
                "E0135",
                "operators declare `precedence` only — associativity is not \
                     a property CkLang spells (no associativity, universal); \
                     same-precedence chains use parentheses",
                label_tok.span,
            )),
            other => diagnostics.push(Diagnostic::error(
                "E0136",
                format!("unknown operator field `{other}` (expected `precedence` or `trait`)"),
                label_tok.span,
            )),
        }
    }
    if precedence.is_none() {
        diagnostics.push(Diagnostic::error(
            "E0137",
            "operator declaration requires a `precedence` field",
            node.span,
        ));
    }
    precedence
}

fn slice(src: &str, span: ck_span::Span) -> &str {
    &src[span.start.to_usize()..span.end.to_usize()]
}
