//! Coherence-key **arity widening** (slice T-1, `plan_traits §1a`,
//! `plan_coherence §1`): the row key is `(TraitId, TypeArity)` — the trait's
//! input positions — so binary-op impls that share a first argument but differ in
//! a later operand are **distinct rows**, and two impls with the same inputs but
//! a different output collide.
//!
//! Driven through the public front-loaded passes (`build_trait_methods` then
//! `build_coherence_table`) over parsed CkLang, so the whole population path —
//! input-position derivation, key building, E0709/E0744 — is exercised end to end.

use ck_hir::Interner;
use ck_resolve::{FileRole, ModuleFile, link_project};
use ck_span::FileId;
use ck_types::{ParsedModule, build_coherence_table, build_trait_methods};

/// Build the coherence table for one page of source and return
/// `(row_count, coherence_diagnostic_codes)`.
fn build(src: &str) -> (usize, Vec<String>) {
    let out = ck_parser::parse(FileId(0), ck_lex::lex(FileId(0), src));
    assert!(out.diagnostics.is_empty(), "parse: {:?}", out.diagnostics);
    let mut interner = Interner::new();
    let linked = link_project(
        [ModuleFile {
            tree: &out.tree,
            src,
            role: FileRole::Impl,
        }],
        &mut interner,
    );
    let page = || ParsedModule {
        tree: &out.tree,
        src,
        module: linked.file_modules[0],
    };
    let (trait_methods, _trait_diags) =
        build_trait_methods([page()], &linked.modules, &mut interner);
    let (table, diags) =
        build_coherence_table([page()], &linked.modules, &trait_methods, &mut interner);
    let codes = diags.iter().map(|d| d.code.to_string()).collect();
    (table.len(), codes)
}

/// P4: `impl Add<I8, I8, I8>` and `impl Add<I8, F32, F32>` share a first operand
/// but differ in the second — the arity key makes them **distinct rows**, no
/// E0709 (the old single-subject key collided them).
#[test]
fn distinct_input_tuples_register_as_distinct_rows() {
    let (rows, codes) = build(
        "mod M\n\
         trait Add<A, B, R> { fn add(x: A, y: B) -> R }\n\
         record I8 { }\n\
         record F32 { }\n\
         impl Add<I8, I8, I8> { }\n\
         impl Add<I8, F32, F32> { }\n",
    );
    assert!(codes.is_empty(), "no collision expected, got {codes:?}");
    assert_eq!(rows, 2, "two distinct-arity rows register");
}

/// Same **inputs** (`[I8, I8]`), different **output** (`I8` vs `F32`): the output
/// is never in the key, so this is one ambiguous key — **E0709**.
#[test]
fn same_inputs_different_output_is_e0709() {
    let (rows, codes) = build(
        "mod M\n\
         trait Add<A, B, R> { fn add(x: A, y: B) -> R }\n\
         record I8 { }\n\
         record F32 { }\n\
         impl Add<I8, I8, I8> { }\n\
         impl Add<I8, I8, F32> { }\n",
    );
    assert_eq!(codes, vec!["E0709"], "same inputs, different R collide");
    assert_eq!(
        rows, 1,
        "only the first of the colliding pair keeps its row"
    );
}

/// A trait whose input arity exceeds six is a hard error — **E0744** (the
/// bounded-everything lock applied to the coherence key). The over-arity impl
/// registers no row.
#[test]
fn input_arity_over_six_is_e0744() {
    let (rows, codes) = build(
        "mod M\n\
         trait Big<A, B, C, D, E, F, G> { fn op(a: A, b: B, c: C, d: D, e: E, f: F, g: G) -> A }\n\
         record T1 { }\nrecord T2 { }\nrecord T3 { }\nrecord T4 { }\n\
         record T5 { }\nrecord T6 { }\nrecord T7 { }\n\
         impl Big<T1, T2, T3, T4, T5, T6, T7> { }\n",
    );
    assert!(
        codes.contains(&"E0744".to_string()),
        "over-arity is E0744: {codes:?}"
    );
    assert_eq!(rows, 0, "the over-arity impl registers no row");
}
