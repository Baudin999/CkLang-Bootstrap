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
use grammar_dsl::graph::{Grammar, STAGE_5_FORWARD_REFS, grammar};
use grammar_dsl::lexer::{
    lexer_glyphs, lexer_ident_chars, lexer_keywords, longest_keyword, operator_glyphs,
};
use grammar_dsl::measure::{Corpus, Peak, measure_corpus};
use grammar_dsl::scan::{Shape, scan};
use grammar_dsl::{
    Production, block_body, char_classes, productions, repo_root, stdlib_dir, stdlib_unit,
    strip_comments, terminals, token_class_spellings, top_level_items,
};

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

/// The `'…'` spellings of the ACCOUNTED productions, split into the two halves
/// of the vocabulary: a spelling of ASCII letters only is a KEYWORD, anything
/// else a GLYPH.
///
/// **Accounted, not declared.** The completeness gate asks whether every
/// keyword the lexer emits has a production that USES it; a spelling mentioned
/// only by a production nothing can reach answers that question with dead
/// surface. Before this narrowing, seven keywords and ten glyphs were held
/// exclusively by orphans, so the gate was green over a grammar that could not
/// derive them.
fn derived_vocabulary() -> (BTreeSet<String>, BTreeSet<String>) {
    let g = grammar();
    let accounted = g.accounted();
    let mut toks = BTreeSet::new();
    for (name, shape) in &g.shapes {
        if accounted.contains(name) {
            toks.extend(shape.toks.iter().cloned());
            // A `sep '…'` spelling is a `GForm::Sep` payload rather than a
            // free-standing `Tok`, and it is still a token the lexer must emit.
            toks.extend(shape.seps.iter().cloned());
        }
    }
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
    let g = grammar();
    let corpus = measure_corpus();

    let mut violations = Vec::new();
    check_depths(&g, &corpus, &mut violations);
    check_max_bounds(&g.prods, &g.shapes, &corpus, &mut violations);
    check_every_bound_is_seeded(&g.shapes, &corpus, &mut violations);
    check_gform_widths(&g, &corpus, &mut violations);
    check_production_width(&g.src, &g.prods, &mut violations);

    assert!(
        violations.is_empty(),
        "Grammar.ckx bound(s) do not match their measurement:\n  - {}\n\n\
         Every bound is corpus-seeded and RATCHETS (`plan_grammar.md` §2e, §7). \
         Resolve by editing the bound in `Grammar.ckx` — updating the measured \
         number in its citing comment in the SAME edit — or by removing the \
         corpus file that outgrew it.",
        violations.join("\n  - ")
    );
}

/// (a) `Production<depth>` is EXACTLY twice the derived activation count.
///
/// The `.ckx` header states the law as "the DECLARED bound is exactly TWICE
/// that measurement. 100% headroom, stated once, never re-negotiated per
/// production." A gate that only checked `>=` would let the law be true of the
/// prose and false of the file — which is how a stated law becomes decoration.
/// So it is checked as an equality, and the failure names the number to write.
fn check_depths(g: &Grammar, corpus: &Corpus, out: &mut Vec<String>) {
    let derived = frames(g, corpus);
    for p in &g.prods {
        let Some(&measured) = derived.get(p.name.as_str()) else {
            continue;
        };
        if p.depth != 2 * measured {
            out.push(format!(
                "`const {}: Production<{}>` — the derived activation count is \
                 {measured}, so the declared depth is {} (§2e: exactly twice)",
                p.name,
                p.depth,
                2 * measured
            ));
        }
    }
}

/// One `max N` bound: the corpus measurement that FLOORS it, the number the
/// file declares, and the written reason that number and not the floor.
struct BoundSeed {
    production: &'static str,
    capture: &'static str,
    /// The measurement the bound may never drop below.
    measured: &'static str,
    floor: usize,
    site: String,
    /// The number `Grammar.ckx` declares. Pinned here as well as in the file:
    /// a declared language limit is architecture, and architecture changes in
    /// two places on purpose (`CLAUDEv2` §6).
    declared: usize,
    /// Why THAT number. Never "headroom" alone — either the multiple of the
    /// measurement, or the external constant it is shared with.
    why: &'static str,
}

/// Which corpus measurement each production's `max N` / `{k,m}` is seeded from,
/// what it declares, and why.
///
/// This table IS the seeding discipline, and it is enforced in THREE
/// directions: a seeded bound that vanished fails [`check_max_bounds`], a bound
/// with no row fails [`check_every_bound_is_seeded`], and a declared number
/// that no longer matches its row fails too — "a bound with no measurement
/// citation is indistinguishable from a magic 64" (`plan_grammar.md` §7).
///
/// **The `why` column is the P0 fix.** The header used to claim ONE law for
/// every bound — "exactly TWICE the measurement" — and the file obeyed it for
/// none of them: the live multipliers ran from 1.09× to 16×. A law that is
/// false of the artifact it governs is worse than no law, because it reads as a
/// gate. So the depths keep the doubling law (checked as an equality, see
/// [`check_depths`]) and every `max N` states its own reason here, gated.
#[rustfmt::skip]
fn max_bound_seeds(c: &Corpus) -> Vec<BoundSeed> {
    // (production, capture, measurement label, peak, declared, why)
    let rows: [(&'static str, &'static str, &'static str, &Peak, usize, &'static str); 31] = [
        ("source_file",    "decls",   "M21 top-level declarations in one file", &c.file_decls,       512, "the declared per-unit declaration limit: 2^9, and 2.4 x the corpus worst case"),
        ("type_expr",      "members", "M19 members of one `or`-union type",     &c.union_members,    32,  "the declared or-union arity, shared with `data_decl`'s cases - a `data` IS the or-union of its cases, so the sugar and the core form carry one limit"),
        ("type_args",      "items",   "M2 type arguments in one `<...>`",       &c.type_args,        8,   "2 x M2"),
        ("type_path",      "step",    "M24 `::` steps in one qualified path",   &c.path_steps,       4,   "2 x M24"),
        ("generic_value",  "rhs",     "M25 operators in one const-generic value", &c.generic_value_ops, 2, "2 x M25"),
        ("generic_params", "params",  "M2 type arguments in one `<...>`",       &c.type_args,        8,   "2 x M2 - a parameter list is the binder side of the same `<...>`"),
        ("turbofish",      "args",    "M2 type arguments in one `<...>`",       &c.type_args,        8,   "2 x M2 - the turbofish pins the same argument list"),
        ("fn_ty",          "params",  "M13 parameters in one `fn (...)`",       &c.fn_params,        16,  "the declared parameter-list arity, 1.3 x M13"),
        ("named_tuple_ty", "fields",  "M4 fields in one named-tuple TYPE",      &c.named_tuple_fields, 16, "the declared named-tuple arity, shared by the TYPE and the LITERAL form (docs/values.md: three forms, one arity discipline)"),
        ("tuple_lit",      "items",   "M5 items in one tuple LITERAL",          &c.tuple_lit_items,  16,  "the same declared named-tuple arity as `named_tuple_ty`"),
        ("attr_block",     "attrs",   "M22 entries in one attribute block",     &c.attrs,            8,   "the declared attribute arity, shared with `type_args`' positional arity - a leaf's attributes are a fixed, small fact list"),
        ("record_decl",    "fields",  "M3 fields in one `record`",              &c.record_fields,    64,  "the declared LANGUAGE limit: `plan_sizes.md` s4 types `Person.fields : List<Field, 64>` with this same number - one constant, two jobs, ratcheted in one place"),
        ("composes_clause","traits",  "M17 names in one `effect`/`composes`",   &c.clause_names,     8,   "1.1 x M17 - the declared clause-name limit"),
        ("variant",        "payload", "M7 payload arity of one `data` case",    &c.variant_payload,  8,   "the declared positional-list arity, shared with `type_args` - a variant payload is a positional type list"),
        ("data_decl",      "cases",   "M6 cases in one `data`",                 &c.data_cases,       32,  "the same declared or-union arity as `type_expr`"),
        ("effect_clause",  "effects", "M17 names in one `effect`/`composes`",   &c.clause_names,     8,   "the same declared clause-name limit"),
        ("where_clause",   "tail",    "M18 predicates in one `where` clause",   &c.where_preds,      8,   "4 x M18"),
        ("floor_body",     "args",    "M23 arguments in one `intrinsic.<op>(...)`", &c.intrinsic_args, 8, "the declared positional-list arity, shared with `type_args`"),
        ("fn_decl",        "params",  "M13 parameters in one `fn (...)`",       &c.fn_params,        16,  "the same declared parameter-list arity"),
        ("trait_decl",     "members", "M14 members in one declaration body",    &c.body_members,     64,  "a declaration body's member list shares `record_decl`'s 64: traits carry FIELDS (docs/traits.md), so its members are the same `Field` list"),
        ("impl_decl",      "members", "M14 members in one declaration body",    &c.body_members,     64,  "the same declared body-member limit"),
        ("effect_decl",    "members", "M14 members in one declaration body",    &c.body_members,     64,  "the same declared body-member limit"),
        ("actor_decl",     "members", "M14 members in one declaration body",    &c.body_members,     64,  "the same declared body-member limit"),
        ("state_block",    "fields",  "M3 fields in one `record`",              &c.record_fields,    64,  "a mock's `state` IS a record; it shares `record_decl`'s declared field limit"),
        ("test_block",     "members", "M14 members in one declaration body",    &c.body_members,     64,  "the same declared body-member limit"),
        ("operator_decl",  "params",  "M13 parameters in one `fn (...)`",       &c.fn_params,        16,  "an operator's signature is a parameter list; the same declared arity"),
        ("block",          "stmts",   "M15 statements in one block",            &c.block_stmts,      256, "the declared statement WIDTH limit: 2^8, and 1.46 x the corpus worst case. Nesting is bounded by the statement rung's `Production<depth>`, not by this"),
        ("if_expr",        "chain",   "M16 arms in one `match`",                &c.match_arms,       16,  "4 x M16 - an else-if chain is the branching pressure a `match` carries, and it is a REPETITION rather than recursion"),
        ("match_expr",     "arms",    "M16 arms in one `match`",                &c.match_arms,       64,  "2 x `data_decl`'s declared case limit: a `match` needs one arm per case, plus guarded arms over the same case"),
        ("list_lit",       "items",   "M20 items in one list literal",          &c.list_items,       128, "the declared list-literal WIDTH limit: 2^7. It was seeded as 2 x M20 when ml_othello's 8x8 board literal (64) was the corpus worst case; that app was deleted 2026-08-17 and M20 fell to 14. The DECLARED bound is unchanged on purpose - it is a language limit, not a ratchet, and lowering it would reject a 30-item literal that is legal today"),
        ("lambda_expr",    "params",  "M13 parameters in one `fn (...)`",       &c.fn_params,        16,  "the same declared parameter-list arity"),
    ];
    rows.into_iter()
        .map(|(production, capture, measured, peak, declared, why)| BoundSeed {
            production,
            capture,
            measured,
            floor: peak.value,
            site: peak.site.clone(),
            declared,
            why,
        })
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
        .map(|s| (s.production, s.capture))
        .collect();
    for (prod, shape) in shapes {
        for (capture, declared) in &shape.maxima {
            if !seeded.contains(&(prod.as_str(), capture.as_str())) {
                out.push(format!(
                    "`{prod}`'s `<{capture}: … {declared}>` is a bound NOTHING \
                     MEASURES. Add a `(\"{prod}\", \"{capture}\", …)` row to \
                     `max_bound_seeds` naming the corpus maximum it is floored \
                     by AND the reason for the number, or it is a magic \
                     capacity (§7)"
                ));
            }
        }
    }
}

/// (b) each `max N` is exactly what its row declares, and never below the
/// measurement that floors it.
fn check_max_bounds(
    prods: &[Production],
    shapes: &BTreeMap<String, Shape>,
    corpus: &Corpus,
    out: &mut Vec<String>,
) {
    let by_name: BTreeMap<&str, &Production> = prods.iter().map(|p| (p.name.as_str(), p)).collect();
    for seed in max_bound_seeds(corpus) {
        let BoundSeed {
            production,
            capture,
            measured,
            floor,
            site,
            declared,
            why,
        } = seed;
        assert!(
            !why.is_empty(),
            "`{production}`'s `<{capture}>` bound carries no reason. Every \
             declared limit is justified in writing (`CLAUDEv2` §3)."
        );
        let Some(p) = by_name.get(production) else {
            out.push(format!(
                "production `{production}` is gone; its seed `{measured}` is orphaned"
            ));
            continue;
        };
        let Some((_, actual)) = shapes[production].maxima.iter().find(|(c, _)| c == capture) else {
            out.push(format!(
                "`{production}`'s `<{capture}: …>` carries no `max N`; every \
                 repetition carries a max (`plan_grammar.md` §2b). Source: `{}`",
                p.source
            ));
            continue;
        };
        if declared < floor {
            out.push(format!(
                "`{production}`'s `<{capture}>` row declares {declared}, below \
                 the measured {measured} = {floor} ({site})"
            ));
        } else if *actual != declared {
            out.push(format!(
                "`{production}`'s `<{capture}: … max {actual}>` disagrees with \
                 its seeding row, which declares {declared} ({why}). Move both \
                 or neither."
            ));
        }
    }
}

/// (c) the `GForm` payload widths, against the corpus and against the file.
///
/// `Alt`'s seed changed in this slice, and the change is the point. It used to
/// be M9 — "distinct top-level declaration keywords" — a corpus proxy, chosen
/// because the surface scanner could not see `|` and so could not measure an
/// alternation at all. Now it can: an `Alt` payload list is a GRAMMAR-INTERNAL
/// quantity, like `Seq`, `Ref` and `Cap`, and its seed is the widest
/// alternation the file itself writes. The old proxy also hid a second error —
/// `decl`'s 14 alternatives were being counted as a `Seq` of 14, which is what
/// "justified" `Seq`'s 16.
fn check_gform_widths(g: &Grammar, corpus: &Corpus, out: &mut Vec<String>) {
    let gform = block_body(&g.src, "data", "GForm").expect("`data GForm` block");
    let widest = |pick: fn(&Shape) -> usize| -> (usize, String) {
        g.shapes
            .iter()
            .map(|(name, s)| (pick(s), name.clone()))
            .max()
            .unwrap_or((0, String::new()))
    };
    let (seq, seq_at) = widest(|s| s.seq_width);
    let (alt, alt_at) = widest(|s| s.alt_width);
    let (cap, cap_at) = widest(|s| s.captures.iter().map(String::len).max().unwrap_or(0));
    let (separator, separator_at) = widest(|s| s.seps.iter().map(String::len).max().unwrap_or(0));
    let name = g
        .prods
        .iter()
        .map(|p| p.name.len())
        .max()
        .unwrap_or_default();
    // `Tok` and `Sep` hold a SPELLING, so their bound is a width plus the
    // terminating slot the `String<N>` newtype needs; the list payloads hold a
    // COUNT and are compared directly.
    let seeds: [(&str, usize, &str, String); 6] = [
        (
            "Tok",
            longest_keyword() + 1,
            "the longest keyword in the lexer's vocabulary, plus one",
            "ck_lex/src/keywords.rs".to_owned(),
        ),
        (
            "Sep",
            separator + 1,
            "the longest separator spelling among the productions, plus one",
            format!("Grammar.ckx `{separator_at}`"),
        ),
        (
            "Alt",
            alt,
            "the widest ALTERNATION among the productions",
            format!("Grammar.ckx `{alt_at}`"),
        ),
        (
            "Seq",
            seq,
            "the widest juxtaposition among the productions",
            format!("Grammar.ckx `{seq_at}`"),
        ),
        (
            "Ref",
            name,
            "the longest production name",
            "Grammar.ckx".to_owned(),
        ),
        (
            "Cap",
            cap,
            "the longest capture name",
            format!("Grammar.ckx `{cap_at}`"),
        ),
    ];
    let _ = corpus;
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

/// The engine's stack, in production ACTIVATIONS, for every production —
/// SCC-aware.
///
/// The arithmetic has two cases, and the second is the one the old
/// two-productions-hard-coded version could not express:
///
///  · **an acyclic production** costs one frame plus the deepest thing it can
///    reach: `1 + max(frames(q))`.
///  · **a recursive component** `S` costs `|S| × (nesting + 1) + exit`. Within
///    one nesting level the engine can activate each member of the component at
///    most once — a second activation without consuming a delimiter would be
///    unbounded recursion, which the grammar does not have — so `|S|` is the
///    per-level cost, `nesting + 1` counts the levels including the outermost,
///    and `exit` is the deepest production the component drops into on the way
///    out. Every member of the component gets the same number, because a cycle
///    has one fixpoint.
///
/// The old version special-cased `type_expr`/`type_args`/`block`/`stmt` by
/// NAME and derived the rest by a plain `1 + max`. That is content in Rust
/// (four production names hard-coded in a test), and it silently mis-sized the
/// statement rung the moment the component grew past `block` ↔ `stmt`: today it
/// has eight members, and `if_expr` came out DEEPER than the `block` that
/// contains it.
fn frames(g: &Grammar, corpus: &Corpus) -> BTreeMap<String, usize> {
    let component = g.components();
    let mut members: BTreeMap<usize, BTreeSet<String>> = BTreeMap::new();
    for (name, id) in &component {
        members.entry(*id).or_default().insert(name.clone());
    }
    let mut done: BTreeMap<usize, usize> = BTreeMap::new();
    let mut out = BTreeMap::new();
    for id in members.keys() {
        component_frames(g, corpus, &component, &members, *id, &mut done);
    }
    for (name, id) in &component {
        out.insert(name.clone(), done[id]);
    }
    out
}

fn component_frames(
    g: &Grammar,
    corpus: &Corpus,
    component: &BTreeMap<String, usize>,
    members: &BTreeMap<usize, BTreeSet<String>>,
    id: usize,
    done: &mut BTreeMap<usize, usize>,
) -> usize {
    if let Some(&known) = done.get(&id) {
        return known;
    }
    let here = &members[&id];
    // The deepest thing this component drops into on its way out. A Stage-5
    // seam contributes the corpus's own expression nesting.
    let mut exit = 0usize;
    for name in here {
        for r in g.refs.get(name).into_iter().flatten() {
            let cost = match component.get(r) {
                Some(&rid) if rid == id => continue,
                Some(&rid) => component_frames(g, corpus, component, members, rid, done),
                None if STAGE_5_FORWARD_REFS.contains(&r.as_str()) => corpus.expr_nesting.value,
                None => 0,
            };
            exit = exit.max(cost);
        }
    }
    let recursive = here.len() > 1
        || here
            .iter()
            .any(|n| g.refs.get(n).is_some_and(|rs| rs.contains(n)));
    let value = if recursive {
        let (what, nesting) = cycle_nesting(here, corpus);
        assert!(
            nesting.value > 0,
            "the recursive component {here:?} is seeded from `{what}`, which the \
             corpus measures at 0 — a cycle with no measured nesting cannot be \
             given a depth (`plan_grammar.md` §2e)."
        );
        here.len() * (nesting.value + 1) + exit
    } else {
        1 + exit
    };
    done.insert(id, value);
    value
}

/// The corpus nesting measurement a recursive component's depth is seeded from.
///
/// Each rung is identified by a production that can only be IN that rung, and a
/// component matching neither is a new recursive component: it needs a corpus
/// measurement of its own before any depth can be declared for it, which is
/// what the panic says.
fn cycle_nesting<'a>(members: &BTreeSet<String>, corpus: &'a Corpus) -> (&'static str, &'a Peak) {
    if members.contains("type_expr") {
        return ("M1 the TYPE rung's angle nesting", &corpus.type_nesting);
    }
    if members.contains("block") {
        return (
            "M11 the STATEMENT rung's brace nesting",
            &corpus.block_nesting,
        );
    }
    panic!(
        "the recursive component {members:?} is a THIRD cycle, and no corpus \
         measurement seeds it. A new recursive component needs its own measured \
         nesting before a depth can be declared for it (`plan_grammar.md` §2e); \
         add the measurement to `grammar_dsl::measure` and the row to \
         `cycle_nesting`, in the same commit as the production that opened the \
         cycle."
    );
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
