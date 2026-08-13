//! The **Stage-1 grammar harness** (`plan_grammar.md` §6): `Grammar.ckx` is
//! validated against the corpus, with no engine.
//!
//! Stage 1 writes the DSL and nothing else — no parser change, no table
//! compiler. What can still be *gated* at that point is everything the file
//! CLAIMS, and this binary gates three things:
//!
//! 1. **The `.ckx` extension really is inert.** `Grammar.ckx` is written as the
//!    language INTENDS it, ahead of what the compiler accepts (see its own
//!    header and its five capability cells), so it must not enter the stdlib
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
//! 3. **Every declared bound is at least the measured corpus maximum.** This is
//!    the ratchet's floor and the answer to "the grammar's `max N` bounds look
//!    like magic numbers" (`plan_grammar.md` §7). The corpus is measured on
//!    every run, so a corpus file that out-nests, out-fields or out-cases a
//!    declared bound fails the suite, and the citations in `Grammar.ckx` cannot
//!    rot into decoration.
//!
//! Pure front-end and pure file reading: no container, no linker, no `#[ignore]`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

mod grammar_dsl;
use grammar_dsl::measure::{Corpus, longest_keyword, measure_corpus};
use grammar_dsl::scan::{Shape, scan};
use grammar_dsl::{
    Production, block_body, productions, repo_root, stdlib_dir, stdlib_unit, strip_comments,
    token_class_spellings, top_level_items,
};

/// The Stage-5 production `tuple_lit` forward-references (`plan_grammar.md` §6 —
/// "the expression grammar joins `Grammar.ckx`"). It is the ONE name a
/// production may reference without declaring, and naming it here is what makes
/// every *other* dangling reference a failure.
const STAGE_5_FORWARD_REFS: &[&str] = &["expr"];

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
//  3. Every declared bound covers the measured corpus maximum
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

/// Which corpus measurement each production's `max N` is seeded from, keyed by
/// `(production, capture)`. This table IS the seeding discipline: a bound with
/// no row here is a bound nothing measures.
fn max_bound_seeds(c: &Corpus) -> Vec<(&'static str, &'static str, &'static str, usize, String)> {
    [
        (
            "type_args",
            "items",
            "M2 type arguments in one `<…>`",
            &c.type_args,
        ),
        (
            "record_decl",
            "fields",
            "M3 fields in one `record`",
            &c.record_fields,
        ),
        (
            "named_tuple_ty",
            "fields",
            "M4 fields in one named-tuple TYPE",
            &c.named_tuple_fields,
        ),
        (
            "tuple_lit",
            "items",
            "M5 items in one tuple LITERAL",
            &c.tuple_lit_items,
        ),
        (
            "variant",
            "payload",
            "M7 payload arity of one `data` case",
            &c.variant_payload,
        ),
        (
            "data_decl",
            "cases",
            "M6 cases in one `data`",
            &c.data_cases,
        ),
    ]
    .into_iter()
    .map(|(p, cap, what, peak)| (p, cap, what, peak.value, peak.site.clone()))
    .collect()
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
        // The recursive component: its fixpoint IS the measurement, not a sum.
        "type_expr" => return corpus.type_frames.value,
        "type_args" => return corpus.type_frames.value - 1,
        // Stage 5's seam: an expression's own nesting is the floor.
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
