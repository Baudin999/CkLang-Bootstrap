//! **The structural gates** — the three properties that make a production set
//! a GRAMMAR rather than a list of forms (`plan_grammar.md` §2e).
//!
//! `grammar_stage1.rs` gates what `Grammar.ckx` CLAIMS: that it is spelled in
//! the closed surface, that its vocabulary reconciles with `ck_lex`, that its
//! bounds cover the corpus. None of that asks whether the grammar DERIVES
//! anything, and before this binary landed nothing did — the file could (and
//! did) carry eighteen productions the start symbol could not reach, four
//! bounds that did not compose, and a vocabulary whose completeness rested on
//! seventeen spellings held exclusively by dead surface.
//!
//! Six gates, five of which found a live defect on their first run:
//!
//!   · **G-R** reachability from `source_file`, with the two declared entry
//!     rungs allow-listed by reason;
//!   · **G-C** bound composition across the condensation, and one shared depth
//!     inside a recursive component;
//!   · **G-O** ordered choice: every `Alt` is decidable by one token, or its
//!     lookahead rule is declared;
//!   · **G-T** the token-class alphabet covers every literal kind `ck_lex`
//!     emits;
//!   · **G-D** the corpus-coverage approximation: every keyword the corpus
//!     opens a top-level item with is one the grammar admits. (The FULL
//!     derivation gate — parse every corpus declaration from the grammar —
//!     needs the Stage-2 engine and is that stage's entry acceptance.)
//!   · **G-M** the header measurement table IS the measurement, regenerated
//!     rather than remembered.
//!   · **G-P** the one bound the PARSER enforces is the number the grammar
//!     declares — the only place today where `Grammar.ckx` is not merely
//!     described but obeyed.
//!
//! Pure file reading: no container, no linker, no `#[ignore]`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;

mod grammar_dsl;
use grammar_dsl::graph::{UNREACHABLE_BY_DESIGN, grammar};
use grammar_dsl::lexer::{lexer_keywords, lexer_literal_kinds};
use grammar_dsl::measure::{Corpus, measure_corpus, top_level_heads, top_level_keywords};
use grammar_dsl::{
    First, alternatives, corpus_sources, data_variants, first_of, repo_root, stdlib_unit,
    strip_comments,
};

// ============================================================================
//  2b. THE GRAMMAR IS A GRAMMAR — reachability, and bounds that compose
// ============================================================================

/// **G-P — the one declared bound the PARSER enforces, reconciled against the
/// grammar that declares it**, so the two cannot drift (Law 4: declared == actual).
/// `max 128` on `list_lit` was declared-and-ignored — a 200-element literal
/// checked clean, the state Law 3 forbids; `ck_parser::LIST_LIT_MAX_ITEMS` is
/// the enforcement (E0148 on the 129th element). Deliberately narrow: the other
/// 28 `max N` bounds are unenforced, and each gains a row here when it lands.
#[test]
fn the_parser_enforces_the_declared_list_literal_bound() {
    let g = grammar();
    let shape = g.shapes.get("list_lit").expect("`list_lit` in Grammar.ckx");
    let (_, declared) = shape
        .maxima
        .iter()
        .find(|(capture, _)| capture == "items")
        .expect("`list_lit`'s `<items: … max N>` bound");
    assert_eq!(
        *declared,
        ck_parser::LIST_LIT_MAX_ITEMS,
        "`Grammar.ckx` declares `list_lit`'s items `max {declared}`, but \
         `ck_parser::LIST_LIT_MAX_ITEMS` enforces {}. A declared limit and its \
         enforcement are ONE number: move both, or neither.",
        ck_parser::LIST_LIT_MAX_ITEMS,
    );
}

/// **G-R — every production is reachable from the start symbol.**
///
/// A production set is a GRAMMAR only if the start symbol derives it. A
/// declaration outside `source_file`'s transitive closure derives nothing: it
/// contributes its keywords to the vocabulary gate (making that gate pass on
/// dead surface), it carries a corpus-seeded bound nothing can ever exercise,
/// and it reads as covered surface while covering nothing. That is the failure
/// mode this gate exists to make loud — and it is the reason the vocabulary
/// gates below compute over the ACCOUNTED closure rather than over the file.
///
/// The two rungs that legitimately sit outside are allow-listed in
/// [`UNREACHABLE_BY_DESIGN`], each with its reason, and both leave the list by
/// a structural event (Stage 5 declares `expr`; the Pratt rows land in
/// `Operators.ck`) rather than by anyone's judgement.
#[test]
fn every_production_is_reachable_from_the_start_symbol() {
    let g = grammar();
    let reachable = g.reachable();
    let exempt: BTreeMap<&str, &str> = UNREACHABLE_BY_DESIGN.iter().copied().collect();

    let orphans: Vec<&str> = g
        .shapes
        .keys()
        .map(String::as_str)
        .filter(|n| !reachable.contains(*n) && !exempt.contains_key(n))
        .collect();
    assert!(
        orphans.is_empty(),
        "{} production(s) are unreachable from `source_file`:\n  - {}\n\n\
         An unreachable production derives nothing. Either give it a `Ref` from \
         the form that uses it, or — if it is entered by a mechanism other than \
         a Ref (the expression rung, the Pratt rung) — add it to \
         `UNREACHABLE_BY_DESIGN` WITH THE REASON, in this commit.",
        orphans.len(),
        orphans.join("\n  - ")
    );

    let stale: Vec<&&str> = exempt.keys().filter(|n| reachable.contains(**n)).collect();
    assert!(
        stale.is_empty(),
        "{} allow-listed production(s) ARE reachable now: {stale:?}\n\n\
         The exemption has been earned back. Delete the row from \
         `UNREACHABLE_BY_DESIGN` — an allow-list entry that no longer allows \
         anything is invisible debt (`CLAUDEv2` §3).",
        stale.len()
    );

    let gone: Vec<&&str> = exempt
        .keys()
        .filter(|n| !g.shapes.contains_key(**n))
        .collect();
    assert!(
        gone.is_empty(),
        "{gone:?} are allow-listed but no longer declared in Grammar.ckx. \
         Remove the rows."
    );
}

/// **G-C — declared bounds COMPOSE** (`CLAUDEv2` §1, rule 4: "bounds compose").
///
/// `Production<depth>` is a stack reservation, and a stack reservation is only
/// a proof if the callee's reservation fits inside the caller's. Two laws, and
/// the second is why the first is not enough:
///
///  1. **Across the condensation** — for a `Ref` from `p` to a production in a
///     DIFFERENT recursive component, `depth(p) >= 1 + depth(q)`: entering `q`
///     costs `p`'s own frame plus everything `q` can reach.
///  2. **Inside a component** — every member of a cycle declares the SAME
///     depth. There is no ordering inside a cycle to compose along, so a
///     member declaring more than its neighbour is not a tighter bound, it is
///     an inconsistent one: whichever number is smaller is the one the engine
///     would blow through first.
///
/// Before this gate, `stmt<40>` referenced `match_expr<44>` and three 40-deep
/// statement forms — the parser would have reserved 40 frames for something
/// that needs 45, and no test said so.
#[test]
fn declared_depths_compose() {
    let g = grammar();
    let component = g.components();
    let depth: BTreeMap<&str, usize> = g.prods.iter().map(|p| (p.name.as_str(), p.depth)).collect();

    let mut violations = Vec::new();
    for p in &g.prods {
        for r in g.refs.get(&p.name).into_iter().flatten() {
            let (Some(&rd), Some(&pc), Some(&rc)) = (
                depth.get(r.as_str()),
                component.get(&p.name),
                component.get(r),
            ) else {
                continue; // a Stage-5 seam: no declared depth to compose with
            };
            if pc == rc {
                if p.depth != rd {
                    violations.push(format!(
                        "`{}<{}>` and `{r}<{rd}>` are in ONE recursive component \
                         but declare different depths — a cycle has one fixpoint, \
                         not two",
                        p.name, p.depth
                    ));
                }
            } else if p.depth < 1 + rd {
                violations.push(format!(
                    "`{}<{}>` refs `{r}<{rd}>`: entering `{r}` costs {} frames, \
                     which is more than `{}` reserves",
                    p.name,
                    p.depth,
                    1 + rd,
                    p.name
                ));
            }
        }
    }
    assert!(
        violations.is_empty(),
        "{} bound-composition violation(s):\n  - {}\n\n\
         A `Production<depth>` that does not cover what it references is not a \
         proof — it is a number. Raise the caller (and re-derive the citation \
         beside it), or lower the callee.",
        violations.len(),
        violations.join("\n  - ")
    );
}

/// Alternations whose arms a single token of lookahead cannot separate, and the
/// DECLARED lookahead rule that separates them instead.
///
/// `plan_grammar.md` §2e now states what the regularity claim actually needs:
/// an ORDERED-CHOICE, left-recursion-free grammar in a deterministic LL class
/// **with declared lookahead**. "Declared" is the operative word — an
/// ordered-choice grammar always *parses*, by trying arms in order, but a
/// bounded-stack engine that must not backtrack needs to know, at each choice
/// point, how many tokens it may look at. This list is where that number is
/// written down, one entry per choice point, and it is what Stage 2's engine
/// implements.
const DECLARED_LOOKAHEAD: &[(&str, &str)] = &[
    (
        "generic_arg",
        "LL(2). `_` is one token. A value argument is `int_lit`/`str_lit` (one \
         token), or an `ident` followed by a `glyph` — the second token is what \
         separates `List<n>` (a type) from `explore::<n - 1>` (a value). A bare \
         `ident` with no operator after it is a TYPE, which is why `type_expr` \
         is the last arm.",
    ),
    (
        "stmt",
        "LL(1) on the eight keyword-opening arms; the trailing `<value: expr> \
         ';'` arm is the ordered-choice default. The block-opening forms are \
         self-terminating (`BlockExprStmt`): a `{ … }` closes the statement \
         without a `;`, so no lookahead past the arm's own first token is \
         needed to know which arm ran.",
    ),
    (
        "type_atom",
        "LL(1). `Fn` and `(|` are exact spellings; the qualified path is the \
         ordered-choice default and is the only arm that opens with `ident`.",
    ),
    (
        "literal",
        "LL(1) by token CLASS: each arm opens with a different literal class, \
         and the two `bool` arms are exact spellings.",
    ),
    (
        "fn_body",
        "LL(1). `{` opens the block arm; `=` opens the other three, which are \
         then separated by their SECOND token — `intrinsic` versus anything \
         else — making the `= intrinsic.<op>(…)` arm LL(2).",
    ),
    (
        "match_arm_body",
        "LL(1). `{` opens the block arm; anything else is the expression arm.",
    ),
    (
        "trait_member",
        "LL(1). `const` and `fn` are exact spellings; the trait FIELD arm is \
         the ordered-choice default and is the only one opening with `ident`.",
    ),
    (
        "actor_member",
        "LL(1) on `let` / `state` / `test`; `fn` opens both the receive slot \
         and a plain helper, which their SECOND token separates (`receive` \
         versus a name), making those two arms LL(2).",
    ),
    ("test_member", "LL(1) on `state` / `seed` / `fn`."),
];

// ============================================================================
//  2c. ORDERED CHOICE — every alternation is decidable
// ============================================================================

/// **G-O — an `Alt`'s arms are separable, or the lookahead is declared.**
///
/// §2b calls `Alt` "finite alternation" and says nothing about how an engine
/// picks an arm. For a backtracking parser that is fine; for the bounded-stack
/// engine §2e promises it is not, because backtracking is unbounded work with
/// an unbounded trail. So the rule is ordered choice with declared lookahead,
/// and this gate is its machine form: every alternation is either separable by
/// ONE token — no two arms can open with the same spelling, and no arm opening
/// with a token CLASS shares a choice point with an arm opening with a spelling
/// that class could match — or it appears in [`DECLARED_LOOKAHEAD`] saying how
/// many tokens the engine needs and why.
#[test]
fn every_alternation_is_decidable_or_declares_its_lookahead() {
    let g = grammar();
    let declared: BTreeMap<&str, &str> = DECLARED_LOOKAHEAD.iter().copied().collect();
    let mut undecided = Vec::new();
    let mut needless = Vec::new();

    for p in &g.prods {
        let arms = alternatives(&p.source);
        if arms.len() < 2 {
            if declared.contains_key(p.name.as_str()) {
                needless.push(p.name.clone());
            }
            continue;
        }
        let firsts: Vec<First> = arms
            .iter()
            .map(|a| first_of(&g.sources, &g.classes, a))
            .collect();
        let clash = (0..firsts.len())
            .flat_map(|i| (i + 1..firsts.len()).map(move |j| (i, j)))
            .find(|(i, j)| firsts[*i].overlaps(&firsts[*j]));
        match (clash, declared.get(p.name.as_str())) {
            (Some((i, j)), None) => undecided.push(format!(
                "`{}`: arm {} and arm {} can both open here — `{}` vs `{}`",
                p.name,
                i + 1,
                j + 1,
                arms[i].trim(),
                arms[j].trim()
            )),
            (None, Some(_)) => needless.push(p.name.clone()),
            _ => {}
        }
    }

    assert!(
        undecided.is_empty(),
        "{} alternation(s) an engine cannot decide with one token:\n  - {}\n\n\
         Ordered choice picks the FIRST arm that matches, so an undeclared \
         overlap means the later arm is unreachable for some inputs and the \
         engine would need to backtrack to find out. Either reorder/reshape the \
         arms so one token separates them, or add the production to \
         `DECLARED_LOOKAHEAD` with the rule that does — the rule Stage 2's \
         engine implements.",
        undecided.len(),
        undecided.join("\n  - ")
    );
    assert!(
        needless.is_empty(),
        "{needless:?} declare a lookahead rule they no longer need — one token \
         now separates every arm. Delete the rows: an unneeded declaration is \
         invisible debt (`CLAUDEv2` §3)."
    );
}

// ============================================================================
//  4b. The alphabet reconciles with the lexer's LITERAL kinds
// ============================================================================

/// The two token classes whose CkLang spelling differs from the lexer's Rust
/// variant name, and why. Every rename is a rename of one word, written down —
/// a mapping table with no justification is how two vocabularies drift into
/// meaning different things.
const CLASS_ALIASES: &[(&str, &str)] = &[
    (
        "StrLit",
        // `StringLit` in the lexer; `str_lit` is the CkLang surface spelling a
        // production writes, and the terminal layer's const is named for the
        // surface, not for the Rust enum.
        "StringLit",
    ),
    (
        "ClaimedLit",
        // `TypedLit` in the lexer. The grammar names the class by WHAT MAKES IT
        // ONE — a settled `Literal<T>` claim (`Types.ck`) — rather than by the
        // lexer's internal name for the token shape.
        "TypedLit",
    ),
];

/// **G-T — the token-class set covers every literal kind the lexer emits.**
///
/// `data TokenClass` is the closed alphabet of the CF rung; `SyntaxKind`'s
/// `…Lit` variants are the literal letters the lexical rung actually produces.
/// A letter with no class is surface the grammar cannot name at any depth — and
/// this gate's first run found two: `CharLit` and `PatternLit`. The second is
/// the sharp one: every `Production` in `Grammar.ckx` IS a `PatternLit`, so the
/// grammar could not tokenize its own source.
#[test]
fn the_token_class_set_covers_the_lexers_literal_kinds() {
    let src = stdlib_unit("Grammar.ckx");
    let aliases: BTreeMap<&str, &str> = CLASS_ALIASES.iter().copied().collect();
    let declared: BTreeSet<String> = data_variants(&src, "TokenClass")
        .into_iter()
        .map(|v| {
            aliases
                .get(v.as_str())
                .map_or(v.clone(), |k| (*k).to_owned())
        })
        .collect();
    let lexer = lexer_literal_kinds();

    let missing: Vec<&String> = lexer.difference(&declared).collect();
    assert!(
        missing.is_empty(),
        "{} literal token kind(s) `ck_lex` emits have no `TokenClass`: \
         {missing:?}\n\n\
         A token class is a LETTER of the grammar's alphabet. A kind with no \
         class cannot appear in any production, at any depth — the grammar is \
         incomplete over the lexer it is written against. Add the variant to \
         `data TokenClass`, its `const … : Terminal` beside the others, and the \
         pin in `tests/architecture/grammar.rs`, in one commit.",
        missing.len()
    );

    let stale: Vec<&(&str, &str)> = CLASS_ALIASES
        .iter()
        .filter(|(_, kind)| !lexer.contains(*kind))
        .collect();
    assert!(
        stale.is_empty(),
        "{stale:?} alias a lexer kind that no longer exists. An alias with no \
         target is a rename nobody finished."
    );
}

// ============================================================================
//  4c. The DERIVABILITY approximation — the grammar accounts for the corpus
// ============================================================================

/// Line heads the corpus writes at brace depth zero that are lexer keywords but
/// do NOT open a declaration, and why a line-oriented reader sees them there.
///
/// The reader this gate uses is line-oriented; the Stage-2 engine is
/// token-oriented and has no such ambiguity, so this list burns down to nothing
/// the moment the engine parses the corpus for real (which is Stage 2's entry
/// acceptance, §6).
const CONTINUATION_HEADS: &[(&str, &str)] = &[
    (
        "else",
        "the continuation line of an `= if … else …` function body — the body \
         opens no brace of its own, so a line reader still sees depth 0",
    ),
    (
        "if",
        "the same: the first line of an `= if …` expression body",
    ),
    (
        "match",
        "the same: the first line of an `= match …` expression body",
    ),
    (
        "not",
        "prose inside a `\"\"\"` documentation block, which the literal blanker \
         reads as three adjacent one-character strings rather than one block",
    ),
];

/// **G-D — `decl`'s FIRST set accounts for every declaration the corpus
/// opens.**
///
/// The full derivation gate — parse every corpus declaration FROM the grammar —
/// needs the Stage-2 engine and is recorded as its entry acceptance
/// (`plan_grammar.md` §6). This is the strongest approximation Stage 1 can run,
/// and it is not a formality: it is the only gate that compares the grammar
/// against the CORPUS rather than against the lexer's tables or against itself.
///
/// The two sides are derived independently — the grammar's side from
/// `Grammar.ckx`'s `decl` production, the corpus's side from `ck_lex`'s keyword
/// table and the corpus text — so the pair is not circular even though
/// [`decl_keywords`] feeds the M21 measurement.
#[test]
fn decl_first_set_covers_the_corpus() {
    let opening = top_level_keywords();
    let lexer = lexer_keywords();
    let excused: BTreeMap<&str, &str> = CONTINUATION_HEADS.iter().copied().collect();

    let mut unaccounted: BTreeMap<String, String> = BTreeMap::new();
    for path in corpus_sources() {
        let raw = fs::read_to_string(&path).expect("read corpus source");
        let site = path.strip_prefix(repo_root()).unwrap_or(&path).display();
        for (head, line) in
            top_level_heads(&strip_comments(&grammar_dsl::measure::blank_prose(&raw)))
        {
            if lexer.contains(&head)
                && !opening.contains(&head)
                && !excused.contains_key(head.as_str())
            {
                unaccounted
                    .entry(head)
                    .or_insert_with(|| format!("{site}:{line}"));
            }
        }
    }
    assert!(
        unaccounted.is_empty(),
        "{} keyword(s) open a top-level item in the corpus that `decl` cannot \
         derive: {unaccounted:?}\n\n\
         The corpus is the grammar's specification (`plan_grammar.md` §6, Stage \
         0). A declaration form the corpus writes and `decl` does not admit is \
         a form the Stage-2 engine would refuse — the grammar is incomplete. \
         Add the alternative to `decl`, or add the head to \
         `CONTINUATION_HEADS` WITH THE REASON a line reader sees it at depth 0.",
        unaccounted.len()
    );

    let stale: Vec<&&str> = excused.keys().filter(|h| opening.contains(**h)).collect();
    assert!(
        stale.is_empty(),
        "{stale:?} are excused as continuation heads but `decl` now opens with \
         them. Delete the rows."
    );
}

// ============================================================================
//  5b. The header's measurement table IS the measurement
// ============================================================================

/// One row of `Grammar.ckx`'s header measurement table.
///
/// The spelling is `M<n> = <value> @ <site> · <label>` — three explicit
/// separators rather than column alignment, so the reader is exact and the
/// table cannot be broken by re-indenting it.
#[derive(PartialEq, Eq, Debug)]
struct Row {
    m: usize,
    value: usize,
    site: String,
    label: String,
}

/// **G-M — the header table is regenerated, not remembered.**
///
/// `Grammar.ckx`'s header carries the corpus maxima every bound cites. Those
/// twenty-one numbers and their sites were prose: written once, never checked,
/// and already rotted — M5's cited site pointed at a comment line, and every
/// site named a file with no line at all because the measurement never produced
/// one. Prose that claims to be a measurement is the exact failure `CLAUDEv2` §3
/// names ("never copy capability facts into prose").
///
/// So the table is now READ and reconciled, value and site, against the corpus
/// measured on this run. The header is a view of the measurement; it cannot
/// drift, because drifting fails.
#[test]
fn the_header_measurement_table_is_the_measurement() {
    let g = grammar();
    let corpus = measure_corpus();
    let declared = header_rows(&g.src);
    let measured = measured_rows(&corpus);
    assert!(
        !declared.is_empty(),
        "Grammar.ckx's header carries no `M<n> = <value> @ <site> · <label>` \
         measurement table. That table is how every bound cites its seed (§7); \
         without it the numbers below are magic capacities."
    );
    assert_eq!(
        declared,
        measured,
        "Grammar.ckx's header measurement table disagrees with the corpus \
         measured on this run.\n\nWrite the table as:\n{}\n\n\
         Every row is machine-produced — value AND site, with a real line \
         number. If a number moved, the corpus moved; update the header and \
         re-derive any bound seeded from it in the same edit.",
        measured
            .iter()
            .map(|r| format!("//   M{} = {} @ {} · {}", r.m, r.value, r.site, r.label))
            .collect::<Vec<_>>()
            .join("\n")
    );
}

/// The measurement table as the corpus reads it on this run.
#[rustfmt::skip]
fn measured_rows(c: &Corpus) -> Vec<Row> {
    let longest = lexer_keywords()
        .into_iter()
        .max_by_key(String::len)
        .expect("a non-empty keyword table");
    let rows: [(usize, usize, String, &str); 25] = [
        (1,  c.type_nesting.value,      c.type_nesting.site.clone(),      "the TYPE rung's angle nesting"),
        (2,  c.type_args.value,         c.type_args.site.clone(),         "type arguments in one `<…>`"),
        (3,  c.record_fields.value,     c.record_fields.site.clone(),     "fields in one `record`"),
        (4,  c.named_tuple_fields.value,c.named_tuple_fields.site.clone(),"fields in one named-tuple TYPE"),
        (5,  c.tuple_lit_items.value,   c.tuple_lit_items.site.clone(),   "items in one tuple LITERAL"),
        (6,  c.data_cases.value,        c.data_cases.site.clone(),        "cases in one `data`"),
        (7,  c.variant_payload.value,   c.variant_payload.site.clone(),   "payload arity of one `data` case"),
        (8,  c.expr_nesting.value,      c.expr_nesting.site.clone(),      "expression nesting depth"),
        (9,  c.decl_keywords.value,     c.decl_keywords.site.clone(),     "distinct top-level declaration keywords"),
        (10, longest.len(),             "ck_lex/src/keywords.rs".to_owned(), "longest keyword spelling"),
        (11, c.block_nesting.value,     c.block_nesting.site.clone(),     "the STATEMENT rung's brace nesting"),
        (12, c.ident_len.value,         c.ident_len.site.clone(),         "longest identifier spelling"),
        (13, c.fn_params.value,         c.fn_params.site.clone(),         "parameters in one `fn (…)`"),
        (14, c.body_members.value,      c.body_members.site.clone(),      "members in one declaration body"),
        (15, c.block_stmts.value,       c.block_stmts.site.clone(),       "statements in one block"),
        (16, c.match_arms.value,        c.match_arms.site.clone(),        "arms in one `match`"),
        (17, c.clause_names.value,      c.clause_names.site.clone(),      "names in one `effect`/`composes` clause"),
        (18, c.where_preds.value,       c.where_preds.site.clone(),       "predicates in one `where` clause"),
        (19, c.union_members.value,     c.union_members.site.clone(),     "members of one `or`-union type"),
        (20, c.list_items.value,        c.list_items.site.clone(),        "items in one list literal"),
        (21, c.file_decls.value,        c.file_decls.site.clone(),        "top-level declarations in one file"),
        (22, c.attrs.value,             c.attrs.site.clone(),             "entries in one attribute block"),
        (23, c.intrinsic_args.value,    c.intrinsic_args.site.clone(),    "arguments in one `intrinsic.<op>(…)`"),
        (24, c.path_steps.value,        c.path_steps.site.clone(),        "`::` steps in one qualified path"),
        (25, c.generic_value_ops.value, c.generic_value_ops.site.clone(), "operators in one const-generic value"),
    ];
    rows.into_iter()
        .map(|(m, value, site, label)| Row { m, value, site, label: label.to_owned() })
        .collect()
}

/// The `M<n> = <value> @ <site> · <label>` rows of the header, in file order.
fn header_rows(src: &str) -> Vec<Row> {
    let mut out = Vec::new();
    for line in src.lines() {
        let Some(rest) = line.trim_start().strip_prefix("//") else {
            continue;
        };
        let rest = rest.trim();
        let Some(rest) = rest.strip_prefix('M') else {
            continue;
        };
        let Some((number, rest)) = rest.split_once('=') else {
            continue;
        };
        let Ok(m) = number.trim().parse::<usize>() else {
            continue;
        };
        let Some((value, rest)) = rest.split_once('@') else {
            continue;
        };
        let Some((site, label)) = rest.split_once('·') else {
            continue;
        };
        let Ok(value) = value.trim().parse::<usize>() else {
            continue;
        };
        out.push(Row {
            m,
            value,
            site: site.trim().to_owned(),
            label: label.trim().to_owned(),
        });
    }
    out
}
