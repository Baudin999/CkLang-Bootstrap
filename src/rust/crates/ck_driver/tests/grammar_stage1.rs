//! The **Stage-1 grammar harness** (`plan_grammar.md` §6): `Grammar.ckx` is
//! validated against the corpus, with no engine.
//!
//! Stage 1 writes the DSL and nothing else — no parser change, no table
//! compiler. What can still be *gated* at that point is everything the file
//! CLAIMS, and this binary gates five things:
//!
//! 1. **The `.ckx` extension really is inert.** `Grammar.ckx` is written as the
//!    language INTENDS it, ahead of what the compiler accepts (see its own
//!    header and its capability cells), so it must not enter the stdlib
//!    closure. `ck_load`'s L2 discovery admits `.ck`/`.ckh` only; this proves it
//!    by dropping a *deliberately unparseable* `.ckx` into a copy of the stdlib
//!    and requiring the closure to stay clean.
//!
//! 2. **Every production is spelled in the closed §2b vocabulary.** A
//!    content-free structural scan — the engine is Stage 2's — admitting exactly
//!    `Tok`, `Class`, `Seq`, `Alt`, `Rep`, `Opt`, `Ref`, `Cap` and their surface
//!    spellings, and refusing an unbounded repetition or a reference to a
//!    production that does not exist.
//!
//! 3. **The token vocabulary is DERIVED, and reconciles with `ck_lex` both
//!    ways** (`plan_grammar.md` §3.1, ruled D7). The closed set of `Tok(…)`
//!    spellings across all productions IS the keyword/punctuation list: a
//!    keyword the lexer emits that no production mentions fails, and a spelling
//!    the lexer cannot emit fails. The glyph half reconciles against the UNION
//!    of `Grammar.ckx` and `Operators.ck`, which is the pair of content units
//!    that own the two halves of the glyph table. This is the machine meaning
//!    of "an actual grammar".
//!
//! 4. **The terminal layer is defined over the lower rung's vocabulary.** Every
//!    `TokenClass` has one `const … : Terminal`; every class those terminals
//!    name is one of `LiteralDSL.ck`'s closed six; and `ident`'s declared
//!    character set is proven equal to `ck_lex`'s own `is_ident_continue`.
//!
//! 5. **Every declared bound is at least the measured corpus maximum, and
//!    every bound is seeded by a measurement.** This is the ratchet's floor and
//!    the answer to "the grammar's `max N` bounds look like magic numbers"
//!    (`plan_grammar.md` §7). The corpus is measured on every run, so a corpus
//!    file that out-nests, out-fields or out-cases a declared bound fails the
//!    suite, a bound with no seeding row fails it too, and the citations in
//!    `Grammar.ckx` cannot rot into decoration.
//!
//! Pure front-end and pure file reading: no container, no linker, no `#[ignore]`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

mod grammar_dsl;
use grammar_dsl::measure::{
    Corpus, Peak, lexer_glyphs, lexer_ident_chars, lexer_keywords, longest_keyword, measure_corpus,
    operator_glyphs,
};
use grammar_dsl::scan::{Shape, scan};
use grammar_dsl::{
    Production, block_body, char_classes, productions, repo_root, stdlib_dir, stdlib_unit,
    strip_comments, terminals, token_class_spellings, top_level_items,
};

/// The Stage-5 productions this file forward-references (`plan_grammar.md` §6 —
/// "the expression grammar joins `Grammar.ckx`"). They are the ONLY names a
/// production may reference without declaring, and naming them here is what
/// makes every *other* dangling reference a failure.
///
/// `pattern` joins `expr` because a pattern is the binder side of an expression
/// — `ConsPattern ::= PathExpr …` is built on a path expression and a literal
/// pattern is `LiteralDSL`'s rung — so the two arrive in the same stage or not
/// at all.
const STAGE_5_FORWARD_REFS: &[&str] = &["expr", "pattern"];

// ============================================================================
//  1. The `.ckx` extension is inert
// ============================================================================

/// A `.ckx` in the stdlib directory is not a module: the loader never reads it,
/// so it can hold surface the compiler does not accept yet without refusing
/// every entry point with a `STDLIB FAULT` banner.
///
/// The proof is adversarial rather than declarative — a `.ckx` whose bytes could
/// not survive the lexer, let alone the parser, dropped beside the real units.
/// If the discovery filter ever widened, this is the test that says so, and it
/// says so before anyone's build breaks on `Grammar.ckx` itself.
#[test]
fn ckx_files_are_inert_to_the_module_loader() {
    let work = repo_root()
        .join("target")
        .join("grammar_stage1")
        .join("ckx_inert");
    let stdlib = work.join("stdlib");
    let _ = fs::remove_dir_all(&work);
    copy_dir(&stdlib_dir(), &stdlib);
    fs::write(
        stdlib.join("Wild.ckx"),
        "this is not CkLang !!! @@@ ### { { { unbalanced\nmod 12345 nonsense\n<<<>>> ||| ???\n",
    )
    .expect("write the adversarial .ckx");

    let (_, files) = ck_driver::app::closure_check_diagnostics(&stdlib, &stdlib);
    let entered = !files.is_empty();
    let _ = fs::remove_dir_all(&work);
    assert!(
        !entered,
        "a `.ckx` file entered the stdlib closure. `Grammar.ckx` depends on \
         `.ckx` being invisible to `ck_load`'s L2 discovery (`.ck`/`.ckh` only); \
         if that filter changed, `Grammar.ckx` must move or become compilable in \
         the same commit."
    );
}

/// `Grammar.ckx` is the `.ckx`, and there is no `.ck`/`.ckh` twin — the pair
/// would be ambiguous about which the loader reads, and a stale twin is exactly
/// how this file could silently start being compiled.
#[test]
fn grammar_is_a_ckx_with_no_compiled_twin() {
    let dir = stdlib_dir();
    assert!(
        dir.join("Grammar.ckx").is_file(),
        "tests/corpus/stdlib/Grammar.ckx is missing"
    );
    for twin in ["Grammar.ck", "Grammar.ckh"] {
        assert!(
            !dir.join(twin).exists(),
            "tests/corpus/stdlib/{twin} exists beside Grammar.ckx. The grammar is \
             ONE content unit; promoting it to a compiled `.ck` is Stage 2/3's \
             move and deletes the `.ckx` in the same commit."
        );
    }
}

// ============================================================================
//  2. The closed surface vocabulary
// ============================================================================

#[test]
fn productions_are_spelled_in_the_closed_surface_vocabulary() {
    let src = stdlib_unit("Grammar.ckx");
    let prods = productions(&src);
    assert!(
        !prods.is_empty(),
        "no `const … : Production<N> = `…`` declarations found in Grammar.ckx"
    );
    let classes = token_class_spellings(&src);
    let declared: BTreeSet<&str> = prods.iter().map(|p| p.name.as_str()).collect();

    let mut violations = Vec::new();
    for p in &prods {
        let mut here = Vec::new();
        let shape = scan(&p.source, &classes, &mut here);
        for r in &shape.refs {
            if !declared.contains(r.as_str()) && !STAGE_5_FORWARD_REFS.contains(&r.as_str()) {
                here.push(format!(
                    "references `{r}`, which is neither a declared production nor \
                     a named Stage-5 forward reference {STAGE_5_FORWARD_REFS:?}"
                ));
            }
        }
        if shape.captures.is_empty() {
            here.push(
                "declares no capture — a production with no `<name: p>` \
                 synthesizes an empty record and can bind nothing"
                    .to_owned(),
            );
        }
        violations.extend(here.into_iter().map(|v| format!("{}: {v}", p.name)));
    }
    assert!(
        violations.is_empty(),
        "Grammar.ckx production(s) outside the closed §2b surface:\n  - {}",
        violations.join("\n  - ")
    );
}

// ============================================================================
//  3. The token vocabulary is DERIVED, and reconciles with the lexer both ways
// ============================================================================

/// The `'…'` spellings of every production, split into the two halves of the
/// vocabulary: a spelling of ASCII letters only is a KEYWORD, anything else a
/// GLYPH.
fn derived_vocabulary() -> (BTreeSet<String>, BTreeSet<String>) {
    let src = stdlib_unit("Grammar.ckx");
    let classes = token_class_spellings(&src);
    let mut errors = Vec::new();
    let mut toks = BTreeSet::new();
    for p in productions(&src) {
        toks.extend(scan(&p.source, &classes, &mut errors).toks);
    }
    assert!(errors.is_empty(), "Grammar.ckx did not scan: {errors:?}");
    toks.into_iter()
        .partition(|t| t.chars().all(|c| c.is_ascii_alphabetic()))
}

/// **THE COMPLETENESS GATE, keyword half** (`plan_grammar.md` §3.1).
///
/// "The token set is derived from `Grammar.ckx`: the closed set of `Tok(…)`
/// spellings across all productions IS the keyword/punctuation list. **No
/// keyword exists that no production mentions.**"
///
/// Both directions are failures, and they mean different things: a lexer
/// keyword no production mentions means the GRAMMAR IS INCOMPLETE — the engine
/// Stage 2 builds from this file could never parse that form. A spelling the
/// lexer cannot emit means the grammar is INVENTING SURFACE — a production that
/// would never match. This equality is the machine meaning of "an actual
/// grammar", and it is what rules D7: the vocabulary lives here, now.
#[test]
fn derived_keyword_vocabulary_reconciles_with_the_lexer() {
    let (derived, _) = derived_vocabulary();
    let lexer = lexer_keywords();
    let missing: Vec<&String> = lexer.difference(&derived).collect();
    let invented: Vec<&String> = derived.difference(&lexer).collect();
    assert!(
        missing.is_empty(),
        "{} keyword(s) the lexer emits are mentioned by NO production: {missing:?}\n\n\
         The grammar is incomplete: a keyword no production mentions is a form \
         the Stage-2 engine could never parse. Add the production that uses it \
         to `Grammar.ckx` (`plan_grammar.md` §3.1), or — if the keyword is dead \
         — de-keyword it in `ck_lex/src/keywords.rs` in the same commit.",
        missing.len()
    );
    assert!(
        invented.is_empty(),
        "{} `Tok('…')` spelling(s) in Grammar.ckx the lexer cannot emit: \
         {invented:?}\n\n\
         A production spelling a token no lexer rule produces can never match. \
         Either the spelling is wrong, or the keyword is genuinely new — in \
         which case it lands in `ck_lex/src/keywords.rs` in the same commit.",
        invented.len()
    );
}

/// **THE COMPLETENESS GATE, glyph half.**
///
/// The glyph vocabulary is owned by TWO content units, and the union is what
/// must equal the lexer's table: `Grammar.ckx` holds the structural punctuation
/// (`::`, `->`, `(|`, `_`, …) and `Operators.ck` holds the operator symbols
/// (docs/operators.md: "every operator symbol is DECLARED here … The compiler
/// holds NO built-in `+`"). The grammar deliberately does NOT enumerate the
/// operators — it names the `glyph` token CLASS — so declaring a new operator
/// stays a one-file change, and the union is still exhaustive.
#[test]
fn derived_glyph_vocabulary_reconciles_with_the_lexer() {
    let (_, derived) = derived_vocabulary();
    let operators = operator_glyphs();
    let declared: BTreeSet<String> = derived.union(&operators).cloned().collect();
    let lexer = lexer_glyphs();
    let missing: Vec<&String> = lexer.difference(&declared).collect();
    let invented: Vec<&String> = declared.difference(&lexer).collect();
    assert!(
        missing.is_empty(),
        "{} glyph(s) the lexer emits are declared by NO content unit: \
         {missing:?}\n\n\
         Every glyph is either structural (a `Tok('…')` in `Grammar.ckx`) or an \
         operator (`operator <fixity> <glyph>` in `Operators.ck`). One the \
         lexer emits and neither declares is a glyph with no owner — the exact \
         Rust-holds-content inversion this plan closes.",
        missing.len()
    );
    assert!(
        invented.is_empty(),
        "{} glyph(s) are declared that the lexer cannot emit: {invented:?}\n\n\
         `ck_lex`'s tables are the IST this content reconciles WITH; replacing \
         them is Stage 2+ work (open debt #48). Until then a declared glyph the \
         lexer cannot produce is dead surface.",
        invented.len()
    );
}

// ============================================================================
//  4. The terminal layer — the alphabet, over the lower rung's vocabulary
// ============================================================================

/// **The terminal alphabet is closed and complete**: one `const … : Terminal`
/// per `TokenClass` variant, in the variant's surface spelling. A class a
/// production may write but no terminal declares would be a letter of the
/// alphabet with no definition.
#[test]
fn every_token_class_has_a_terminal_declaration() {
    let src = stdlib_unit("Grammar.ckx");
    let classes = token_class_spellings(&src);
    let declared: BTreeSet<String> = terminals(&src).into_iter().map(|t| t.name).collect();
    assert_eq!(
        declared, classes,
        "the terminal layer and `data TokenClass` disagree.\n  terminals: \
         {declared:?}\n  classes:   {classes:?}\n\n\
         Every token class is a letter of the grammar's alphabet and carries a \
         `const <spelling>: Terminal` saying how wide it is, which of \
         `LiteralDSL.ck`'s classes its characters come from, and which content \
         unit declares its membership."
    );
}

/// **The terminal layer composes the lower rung; it does not re-implement it.**
///
/// `LiteralDSL.ck:50-55`: "there are NO user-defined classes (that would unbound
/// the DSL)". A terminal may name the closed six and nothing else — the layering
/// law of `LiteralDSL.ck:15-19` read from above.
///
/// `owner` is checked the same way: it names a real stdlib content unit, because
/// a terminal whose membership nothing declares is a class with no members.
#[test]
fn terminals_are_defined_over_the_closed_character_classes() {
    let src = stdlib_unit("Grammar.ckx");
    let closed = char_classes(&stdlib_unit("LiteralDSL.ck"));
    let mut violations = Vec::new();
    for t in terminals(&src) {
        for class in &t.classes {
            if !closed.contains_key(class) {
                violations.push(format!(
                    "terminal `{}` names the character class `{class}`, which is \
                     not one of `LiteralDSL.ck`'s closed set {:?}",
                    t.name,
                    closed.keys().collect::<Vec<_>>()
                ));
            }
        }
        if !stdlib_dir().join(format!("{}.ck", t.owner)).is_file() {
            violations.push(format!(
                "terminal `{}`'s owner `{}` is not a stdlib content unit",
                t.name, t.owner
            ));
        }
    }
    assert!(
        violations.is_empty(),
        "Grammar.ckx terminal layer:\n  - {}\n\n\
         The terminals are DEFINED IN TERMS OF the lower rung's vocabulary. A \
         seventh character class is a `const` in `LiteralDSL.ck` plus an arm in \
         the engine's `in_class` dispatch — never an invention up here.",
        violations.join("\n  - ")
    );
}

/// **`ident` reconciles with the lexer's identifier rule, both ways.**
///
/// The identifier is the one terminal whose character set is fully declared
/// here (`alpha ∪ alnum ∪ '_'`), and the lexer's `is_ident_continue` is the IST
/// it must describe exactly. A mismatch either way means the grammar's alphabet
/// and the lexer's disagree about what a name is.
///
/// The `'_'` residue is why the rule cannot simply move down into
/// `LiteralDSL.ck` today: no closed class carries `_`, and `LiteralDSL.ck:90`'s
/// `Alt` is single-CHAR, so `alpha | '_'` is outside the regular rung's closed
/// form set. That is the terminal-layer half of open debt #48; this gate is what
/// keeps the two descriptions from drifting until Stage 2 collapses them.
#[test]
fn the_ident_terminal_and_the_lexer_describe_one_character_set() {
    let src = stdlib_unit("Grammar.ckx");
    let closed = char_classes(&stdlib_unit("LiteralDSL.ck"));
    let ident = terminals(&src)
        .into_iter()
        .find(|t| t.name == "ident")
        .expect("`const ident: Terminal` in Grammar.ckx");
    let mut declared: BTreeSet<(char, char)> = BTreeSet::new();
    for class in &ident.classes {
        declared.extend(closed.get(class).into_iter().flatten().copied());
    }
    declared.extend(ident.extra.iter().map(|c| (*c, *c)));
    assert_eq!(
        declared,
        lexer_ident_chars(),
        "the `ident` terminal and `ck_lex`'s `is_ident_continue` describe \
         different character sets.\n  Grammar.ckx: {declared:?}\n  ck_lex:      \
         {:?}\n\n\
         The grammar's alphabet and the lexer's must be the same set. Move \
         whichever is wrong; `extra` is where a character no closed class \
         carries is declared, and it is the measured reason the rule has not \
         moved into `LiteralDSL.ck` (open debt #48).",
        lexer_ident_chars()
    );
    let measured = measure_corpus().ident_len;
    assert!(
        ident.width >= measured.value,
        "`const ident: Terminal`'s `width: {}` is below the longest identifier \
         the corpus spells ({} chars, {}). Every terminal width is corpus-seeded \
         and RATCHETS (`plan_grammar.md` §2e).",
        ident.width,
        measured.value,
        measured.site
    );
}

// ============================================================================
//  5. Every declared bound covers the measured corpus maximum
// ============================================================================

#[test]
fn every_declared_bound_covers_the_measured_corpus_maximum() {
    let src = stdlib_unit("Grammar.ckx");
    let prods = productions(&src);
    let classes = token_class_spellings(&src);
    let corpus = measure_corpus();

    let mut shapes: BTreeMap<String, Shape> = BTreeMap::new();
    let mut refs: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut scan_errors = Vec::new();
    for p in &prods {
        let shape = scan(&p.source, &classes, &mut scan_errors);
        refs.insert(p.name.clone(), shape.refs.clone());
        shapes.insert(p.name.clone(), shape);
    }
    assert!(
        scan_errors.is_empty(),
        "Grammar.ckx did not scan: {scan_errors:?}"
    );

    let mut violations = Vec::new();
    check_depths(&prods, &refs, &corpus, &mut violations);
    check_max_bounds(&prods, &shapes, &corpus, &mut violations);
    check_every_bound_is_seeded(&shapes, &corpus, &mut violations);
    check_gform_widths(&src, &prods, &shapes, &corpus, &mut violations);
    check_production_width(&src, &prods, &mut violations);

    assert!(
        violations.is_empty(),
        "Grammar.ckx bound(s) below the measured corpus maximum:\n  - {}\n\n\
         Every bound is corpus-seeded and RATCHETS (`plan_grammar.md` §2e, §7). \
         Resolve by raising the bound in `Grammar.ckx` — updating the measured \
         number in its citing comment in the SAME edit — or by removing the \
         corpus file that outgrew it.",
        violations.join("\n  - ")
    );
}

/// (a) `Production<depth>` ≥ the measured activation count.
fn check_depths(
    prods: &[Production],
    refs: &BTreeMap<String, BTreeSet<String>>,
    corpus: &Corpus,
    out: &mut Vec<String>,
) {
    for p in prods {
        let measured = frames(&p.name, refs, corpus, &mut Vec::new());
        if p.depth < measured {
            out.push(format!(
                "`const {}: Production<{}>` is below its measured floor of \
                 {measured} activations (the corpus reaches the type-expression \
                 cycle at {})",
                p.name, p.depth, corpus.type_frames.site
            ));
        }
    }
}

/// Which corpus measurement each production's `max N` / `{k,m}` is seeded from,
/// keyed by `(production, capture)`. This table IS the seeding discipline, and
/// it is enforced in BOTH directions: a seeded bound that vanished fails
/// [`check_max_bounds`], and a bound with no row here fails
/// [`check_every_bound_is_seeded`] — "a bound with no measurement citation is
/// indistinguishable from a magic 64" (`plan_grammar.md` §7).
#[rustfmt::skip]
fn max_bound_seeds(c: &Corpus) -> Vec<(&'static str, &'static str, &'static str, usize, String)> {
    let rows: [(&'static str, &'static str, &'static str, &Peak); 27] = [
        ("type_args",      "items",   "M2 type arguments in one `<…>`",            &c.type_args),
        ("generic_params", "params",  "M2 type arguments in one `<…>`",            &c.type_args),
        ("turbofish",      "args",    "M2 type arguments in one `<…>`",            &c.type_args),
        ("record_decl",    "fields",  "M3 fields in one `record`",                 &c.record_fields),
        ("state_block",    "fields",  "M3 fields in one `record`",                 &c.record_fields),
        ("operator_decl",  "fields",  "M3 fields in one `record`",                 &c.record_fields),
        ("named_tuple_ty", "fields",  "M4 fields in one named-tuple TYPE",         &c.named_tuple_fields),
        ("tuple_lit",      "items",   "M5 items in one tuple LITERAL",             &c.tuple_lit_items),
        ("data_decl",      "cases",   "M6 cases in one `data`",                    &c.data_cases),
        ("variant",        "payload", "M7 payload arity of one `data` case",       &c.variant_payload),
        ("block",          "stmts",   "M15 statements in one block",               &c.block_stmts),
        ("fn_decl",        "params",  "M13 parameters in one `fn (…)`",            &c.fn_params),
        ("fn_ty",          "params",  "M13 parameters in one `fn (…)`",            &c.fn_params),
        ("lambda_expr",    "params",  "M13 parameters in one `fn (…)`",            &c.fn_params),
        ("trait_decl",     "members", "M14 members in one declaration body",       &c.body_members),
        ("impl_decl",      "methods", "M14 members in one declaration body",       &c.body_members),
        ("effect_decl",    "ops",     "M14 members in one declaration body",       &c.body_members),
        ("actor_decl",     "members", "M14 members in one declaration body",       &c.body_members),
        ("test_block",     "members", "M14 members in one declaration body",       &c.body_members),
        ("match_expr",     "arms",    "M16 arms in one `match`",                   &c.match_arms),
        ("if_expr",        "chain",   "M16 arms in one `match`",                   &c.match_arms),
        ("composes_clause","traits",  "M17 names in one `effect`/`composes`",      &c.clause_names),
        ("effect_clause",  "effects", "M17 names in one `effect`/`composes`",      &c.clause_names),
        ("where_clause",   "tail",    "M18 predicates in one `where` clause",      &c.where_preds),
        ("union_ty",       "members", "M19 members of one `or`-union type",        &c.union_members),
        ("list_lit",       "items",   "M20 items in one list literal",             &c.list_items),
        ("source_file",    "decls",   "M21 top-level declarations in one file",    &c.file_decls),
    ];
    rows.into_iter()
        .map(|(p, cap, what, peak)| (p, cap, what, peak.value, peak.site.clone()))
        .collect()
}

/// (b2) every declared bound is seeded by a row of [`max_bound_seeds`].
fn check_every_bound_is_seeded(
    shapes: &BTreeMap<String, Shape>,
    corpus: &Corpus,
    out: &mut Vec<String>,
) {
    let seeded: BTreeSet<(&str, &str)> = max_bound_seeds(corpus)
        .into_iter()
        .map(|(p, cap, _, _, _)| (p, cap))
        .collect();
    for (prod, shape) in shapes {
        for (capture, declared) in &shape.maxima {
            if !seeded.contains(&(prod.as_str(), capture.as_str())) {
                out.push(format!(
                    "`{prod}`'s `<{capture}: … {declared}>` is a bound NOTHING \
                     MEASURES. Add a `(\"{prod}\", \"{capture}\", …)` row to \
                     `max_bound_seeds` naming the corpus maximum it is seeded \
                     from, or the number is a magic capacity (§7)"
                ));
            }
        }
    }
}

/// (b) each `max N` ≥ the corpus maximum it was seeded from.
fn check_max_bounds(
    prods: &[Production],
    shapes: &BTreeMap<String, Shape>,
    corpus: &Corpus,
    out: &mut Vec<String>,
) {
    let by_name: BTreeMap<&str, &Production> = prods.iter().map(|p| (p.name.as_str(), p)).collect();
    for (prod, capture, what, measured, site) in max_bound_seeds(corpus) {
        let Some(p) = by_name.get(prod) else {
            out.push(format!(
                "production `{prod}` is gone; its seed `{what}` is orphaned"
            ));
            continue;
        };
        let Some((_, declared)) = shapes[prod].maxima.iter().find(|(c, _)| c == capture) else {
            out.push(format!(
                "`{prod}`'s `<{capture}: …>` carries no `max N`; every repetition \
                 carries a max (`plan_grammar.md` §2b). Source: `{}`",
                p.source
            ));
            continue;
        };
        if *declared < measured {
            out.push(format!(
                "`{prod}`'s `<{capture}: … max {declared}>` is below the measured \
                 {what} = {measured} ({site})"
            ));
        }
    }
}

/// (c) the `GForm` payload widths, against the corpus and against the file.
fn check_gform_widths(
    src: &str,
    prods: &[Production],
    shapes: &BTreeMap<String, Shape>,
    corpus: &Corpus,
    out: &mut Vec<String>,
) {
    let gform = block_body(src, "data", "GForm").expect("`data GForm` block");
    let seeds: [(&str, usize, &str, String); 5] = [
        (
            "Tok",
            longest_keyword(),
            "the longest keyword in the lexer's vocabulary",
            "ck_lex/src/keywords.rs".to_owned(),
        ),
        (
            "Alt",
            corpus.decl_keywords.value,
            "M9 distinct top-level declaration keywords",
            corpus.decl_keywords.site.clone(),
        ),
        (
            "Seq",
            shapes.values().map(|s| s.seq_width).max().unwrap_or(0),
            "the widest juxtaposition among the productions",
            "Grammar.ckx".to_owned(),
        ),
        (
            "Ref",
            prods.iter().map(|p| p.name.len()).max().unwrap_or(0),
            "the longest production name",
            "Grammar.ckx".to_owned(),
        ),
        (
            "Cap",
            shapes
                .values()
                .flat_map(|s| s.captures.iter().map(String::len))
                .max()
                .unwrap_or(0),
            "the longest capture name",
            "Grammar.ckx".to_owned(),
        ),
    ];
    for (variant, measured, what, site) in seeds {
        match variant_width(&gform, variant) {
            None => out.push(format!("`GForm::{variant}` carries no bound to check")),
            Some(declared) if declared < measured => out.push(format!(
                "`GForm::{variant}`'s bound {declared} is below {what} = {measured} ({site})"
            )),
            Some(_) => {}
        }
    }
}

/// (d) `newtype Production<depth> = String<N>` holds the longest production.
fn check_production_width(src: &str, prods: &[Production], out: &mut Vec<String>) {
    let longest = prods.iter().map(|p| p.source.len()).max().unwrap_or(0);
    let declared =
        newtype_string_bound(src, "Production").expect("`newtype Production<…> = String<N>` bound");
    if declared < longest {
        out.push(format!(
            "`newtype Production<depth> = String<{declared}>` cannot hold the \
             longest production source ({longest} bytes)"
        ));
    }
}

/// The engine's stack, in production activations, for `name` — itself plus
/// everything it transitively references, with the one measured cycle
/// (`type_expr` ↔ `type_args`) unrolled to the multiplicity the corpus exhibits.
fn frames(
    name: &str,
    refs: &BTreeMap<String, BTreeSet<String>>,
    corpus: &Corpus,
    visiting: &mut Vec<String>,
) -> usize {
    match name {
        // The two recursive components — the TYPE rung and the STATEMENT rung.
        // Each fixpoint IS a measurement, not a sum.
        "type_expr" => return corpus.type_frames.value,
        "type_args" => return corpus.type_frames.value - 1,
        "block" => return corpus.block_frames.value,
        "stmt" => return corpus.block_frames.value - 1,
        // Stage 5's seams: an expression's own nesting is the floor.
        n if STAGE_5_FORWARD_REFS.contains(&n) => return corpus.expr_nesting.value,
        _ => {}
    }
    assert!(
        !visiting.iter().any(|v| v == name),
        "production cycle {visiting:?} -> `{name}` has no measured multiplicity. \
         A new recursive component needs a corpus measurement of its own before a \
         depth can be declared for it (`plan_grammar.md` §2e)."
    );
    visiting.push(name.to_owned());
    let inner = refs.get(name).map_or(0, |rs| {
        rs.iter()
            .map(|r| frames(r, refs, corpus, visiting))
            .max()
            .unwrap_or(0)
    });
    visiting.pop();
    1 + inner
}

/// The last `<…, N>` bound inside `data GForm`'s `<variant>(…)` payload.
fn variant_width(gform_body: &str, variant: &str) -> Option<usize> {
    let item = top_level_items(gform_body)
        .into_iter()
        .find(|i| i.trim().starts_with(&format!("{variant}(")))?;
    let open = item.rfind('<')?;
    let close = item[open..].find('>')? + open;
    item[open + 1..close]
        .rsplit(',')
        .next()?
        .trim()
        .parse()
        .ok()
}

/// The `N` of `newtype <name>… = String<N>`.
fn newtype_string_bound(src: &str, name: &str) -> Option<usize> {
    let line = strip_comments(src)
        .lines()
        .find(|l| l.trim_start().starts_with(&format!("newtype {name}")))?
        .to_owned();
    let at = line.rfind("String<")? + "String<".len();
    let close = line[at..].find('>')? + at;
    line[at..close].trim().parse().ok()
}

/// Copy a directory tree (the stdlib) into a fresh location.
fn copy_dir(from: &Path, to: &PathBuf) {
    fs::create_dir_all(to).expect("create work dir");
    for entry in fs::read_dir(from).expect("read stdlib").flatten() {
        let path = entry.path();
        let target = to.join(entry.file_name());
        if path.is_dir() {
            copy_dir(&path, &target);
        } else {
            fs::copy(&path, &target).expect("copy stdlib file");
        }
    }
}
