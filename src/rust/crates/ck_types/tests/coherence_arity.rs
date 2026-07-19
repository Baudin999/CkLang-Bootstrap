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
    let (table, diags) = build_coherence_table(
        [page()],
        &linked.modules,
        &trait_methods,
        &mut interner,
        &[],
    );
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

/// The named-tuple **seal** (E0745, `plan_values_02.md` §2a, debt #13): a
/// `(| a: P, b: P |)` named tuple as an impl-head type argument is sealed — it
/// can never be a trait's type argument — so exactly one E0745 fires and the
/// impl registers no row. (Record component types so they resolve to nominals;
/// a `Ty::Unknown` component would collapse the whole `NamedTuple`.)
#[test]
fn named_tuple_impl_head_fires_e0745() {
    let (rows, codes) = build(
        "mod M\n\
         trait Show { }\n\
         record P { }\n\
         impl Show<(| a: P, b: P |)> { }\n",
    );
    assert_eq!(codes, vec!["E0745"], "the named-tuple head is sealed");
    assert_eq!(rows, 0, "a sealed impl head registers no row");
}

/// The seal is a TYPE-KIND match on `Ty::NamedTuple` — an ordinary nominal impl
/// head never trips it (no false positive).
#[test]
fn nominal_impl_head_does_not_fire_e0745() {
    let (_rows, codes) = build(
        "mod M\n\
         trait Show { }\n\
         record Cat { }\n\
         impl Show<Cat> { }\n",
    );
    assert!(
        !codes.contains(&"E0745".to_string()),
        "no seal on a nominal impl: {codes:?}"
    );
}

/// A POSITIONAL tuple impl head (`(| P, P |)`, a `Ty::Tuple`) is a different,
/// silently-unsupported shape — it keeps today's no-row behavior and does NOT
/// fire the named-tuple seal.
#[test]
fn positional_tuple_impl_head_does_not_fire_e0745() {
    let (_rows, codes) = build(
        "mod M\n\
         trait Show { }\n\
         record P { }\n\
         impl Show<(| P, P |)> { }\n",
    );
    assert!(
        !codes.contains(&"E0745".to_string()),
        "the seal is named-tuple only: {codes:?}"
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
