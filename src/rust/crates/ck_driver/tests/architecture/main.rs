//! Architectural-rule tests, enforced as a unit test per the project quality
//! gates ([../../../../docs/principles.md#quality-rules-non-negotiable]).
//!
//! These tests describe the *intended* crate-dependency graph and source
//! shape as constants, and validate the workspace's actual files against
//! them. Any drift — a new dependency, an oversized file, a giant function
//! — fails a test that the user (or AI) must consciously resolve: update
//! the constant, fix the code, or justify the change.
//!
//! Rules:
//!   R1: every inter-crate dependency declared in any workspace Cargo.toml
//!       must appear in `EXPECTED_GRAPH` for the depending crate.
//!   R2: the directed graph induced by `EXPECTED_GRAPH` is acyclic.
//!   R3: no `.rs` file under `crates/*/src` or `crates/*/tests` exceeds
//!       `MAX_FILE_LOC` lines. Threshold is a ratchet: lower it when
//!       refactoring shrinks the worst-case file.
//!   R4: no function body in those files exceeds `MAX_FN_LOC` lines.
//!       `R4_ALLOWLIST` carries the small set of exemptions, each with a
//!       one-line justification per the project's allow-list policy.
//!   R7: no Rust name-keyed primitive-trait table survives (traits T-2,
//!       debt #4) — `PRIMITIVE_TRAITS` is deleted; primitive trait-satisfaction
//!       flows only through registered coherence rows (`plan_traits §0`).
//!   F1: `intrinsic.*` is confined to `Floor.ck` — no other corpus `.ck`
//!       source may name a machine opcode (`plan_intrinsics.md` §5.1).
//!   F2: the floor registry is closed and 1:1 — every `intrinsic.<opcode>`
//!       in `Floor.ck` is a sanctioned §2 leaf (or the §2a `tick` grain),
//!       and every bare `= intrinsic` compound anywhere in the corpus is in
//!       the ratcheting `CONDEMNED_COMPOUNDS` allow-list, each entry carrying
//!       its owning-slice justification (`plan_intrinsics.md` §5.2, §3).
//!   V1–V5: the value/scalar-model rules (`mod values`). V5 (the scalar-repr
//!       collapse, debt #43): the deleted 4-bucket `ScalarKind` width enum stays
//!       gone — the width/repr channel carries the general `ValueRepr`, so no
//!       bucket enum re-forms under any name.
//!   R9: the killed inverted supervisor topology stays dead (`mod actors`,
//!       owner 2026-07-24) — the Supervisor is an ordinary actor started by
//!       Bootstrap; no bespoke `begin`/`finish`/free-`start` surface, no
//!       generated child-births-its-parent call.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};

/// The comment-/string-aware `fn`-body scanner R4 measures with.
mod scan;
use scan::find_function_bodies;

/// R9 (actors, owner 2026-07-24) — the killed inverted supervisor topology
/// stays dead; split to a sibling module to hold this file under its own R3 cap.
mod actors;
/// The F1/F2 floor-confinement + closed-registry rules (slice 1) — split to a
/// sibling module to hold this file under its own R3 cap.
mod floor;
mod literals; // front-end floor-drift lock (slice_prelude arch-test 1)
/// O1/O2 (operators B1, `plan_operators.md` §6.1) — the parser holds no
/// hard-coded operator symbol/precedence/fixity; split to a sibling module to
/// hold this file under its own R3 cap.
mod operators;
mod primitives;
/// R7 (traits T-2) — the deleted name-keyed primitive-trait table stays dead;
/// split to a sibling module to hold this file under its own R3 cap.
mod traits;
mod values;

/// The intended dependency graph. Each entry is
/// `(crate_name, &[direct_workspace_deps])`. Keep alphabetised by crate name
/// — alphabetical order makes drift PR-reviewable at a glance.
///
/// Adding a crate or an edge means editing this table and the corresponding
/// `Cargo.toml` in the same change.
const EXPECTED_GRAPH: &[(&str, &[&str])] = &[
    (
        "ck_cktest",
        &[
            "ck_diag",
            "ck_hir",
            "ck_lex",
            "ck_load",
            "ck_parser",
            "ck_resolve",
            "ck_span",
            "ck_syntax",
            "ck_types",
        ],
    ),
    // The Cranelift backend (LC0 crate split): Floor IR → Cranelift IR → native
    // object. It consumes ck_lower's *public* Floor IR nodes and side-tables only
    // — the crate boundary is the enforcement that codegen cannot reach into the
    // lowering pass or re-derive its decisions. The five `cranelift-*` registry
    // crates live here (and only here — R1 tracks path deps, but `cargo tree -p
    // ck_lower` staying cranelift-free is the LC0 observable). ck_hir/ck_types:
    // the emitters read HIR ids (FnId/LocalId/Symbol/ItemRef) and checked `Ty`
    // (shape/`LeafRepr`-keyed — no `Primitive`) today; the LC cascade shrinks that surface.
    ("ck_codegen", &["ck_hir", "ck_lower", "ck_span", "ck_types"]),
    ("ck_db", &[]),
    ("ck_diag", &["ck_span"]),
    // Standalone docs-tree link gate; std-only, no workspace deps by design.
    ("ck_docs_linkchecker", &[]),
    // The driver hosts the `ckc` CLI: it runs the front-end
    // (lex/parse/syntax → ck_resolve + ck_hir) over a file and renders the
    // diagnostics. The codegen path lowers via `ck_lower` (HIR → Floor IR),
    // emits via `ck_codegen` (Floor IR → object), and links freestanding
    // against `ck_start.o` (`link::link_executable_freestanding_at`). The run
    // path drives the type-check cascade (signature lift + table builders +
    // check_fn_body) — hence the ck_types edge. `ck_wire` is the host-side
    // meta-stream decoder (the compiled CkLang program is the emitter; the
    // driver only READS observability — plan.md §1).
    (
        "ck_driver",
        &[
            "ck_cktest",
            "ck_codegen",
            "ck_diag",
            "ck_hir",
            "ck_lex",
            "ck_load",
            "ck_lower",
            "ck_parser",
            "ck_resolve",
            "ck_span",
            "ck_syntax",
            "ck_types",
            "ck_wire",
        ],
    ),
    ("ck_effects", &["ck_diag", "ck_hir", "ck_span"]),
    // Tiny stdin->stdout syntax-highlighting helper spawned by the
    // bootstrap CkEditor; lexer-only, so it depends on nothing past ck_lex.
    ("ck_highlight", &["ck_lex", "ck_span"]),
    ("ck_hir", &["ck_span"]),
    ("ck_lex", &["ck_diag", "ck_span"]),
    // The module loader (L1/L2) plus its filesystem abstraction. It discovers,
    // reads, parses, and pairs source files, so it depends on the front-end
    // (lex + parse + CST) and the diagnostic/span vocabulary. It does *not*
    // depend on ck_resolve — the linker consumes the loader's output, never the
    // reverse. See docs/impl/module-system/README.md.
    (
        "ck_load",
        &["ck_diag", "ck_lex", "ck_parser", "ck_span", "ck_syntax"],
    ),
    // The lowering *pass* only (LC0 crate split): the Floor IR + the
    // `HIR → Floor IR` pass + the body-allocation (arena) analysis. It consumes
    // the typed HIR (`ck_hir` tree + `ck_types::TypeckResults`) and produces a
    // fresh owned Floor IR tree; it carries source spans (`ck_span`)
    // node-for-node. NO Cranelift — the backend is `ck_codegen`, and this row
    // staying cranelift-free is the boundary. See docs/impl/lowering/.
    ("ck_lower", &["ck_hir", "ck_span", "ck_types"]),
    ("ck_parser", &["ck_diag", "ck_lex", "ck_span", "ck_syntax"]),
    (
        "ck_playground",
        &[
            "ck_cktest",
            "ck_diag",
            "ck_lex",
            "ck_parser",
            "ck_span",
            "ck_syntax",
        ],
    ),
    // ck_parser (operators B2): the desugar reads the parser's settled operator table.
    (
        "ck_resolve",
        &["ck_diag", "ck_hir", "ck_parser", "ck_span", "ck_syntax"],
    ),
    ("ck_span", &[]),
    ("ck_syntax", &["ck_lex", "ck_span"]),
    // TY2 (the bidirectional core) lifts CST type positions, walks lowered
    // HIR bodies, and emits E07xx — so the type checker depends on the
    // resolver (LinkedProject / ResolvedBody / lower_body) and on the CST
    // (TypeRef + the param / fn / let accessors). See
    // docs/impl/type-system/TY2-synthesis-core.md.
    (
        "ck_types",
        &["ck_diag", "ck_hir", "ck_resolve", "ck_span", "ck_syntax"],
    ),
    // The host-side meta-stream event model + wire codec (FS8): everything
    // that EMITS is lowered CkLang (`Meta.ck`); Rust only reads the stream
    // back. The event variants carry a source `Span` in their `site` fields —
    // hence the ck_span edge. The write half of the codec stays as the
    // executable wire specification the round-trip tests + checked-in libc
    // goldens pin. See docs/impl/runtime/03-meta-wire.md.
    ("ck_wire", &["ck_span"]),
    ("ckc", &["ck_driver"]),
];

#[test]
fn r1_manifests_match_expected_graph() {
    let workspace_root = workspace_root();
    let mut errors = Vec::new();

    // Set-of-crates check: every directory under `crates/` must appear
    // in EXPECTED_GRAPH, otherwise R3/R4 silently skip it.
    let expected_crates: BTreeSet<&str> = EXPECTED_GRAPH.iter().map(|(c, _)| *c).collect();
    let actual_crates: BTreeSet<String> = fs::read_dir(workspace_root.join("crates"))
        .expect("read crates/ dir")
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    let extra_dirs: Vec<_> = actual_crates
        .iter()
        .filter(|c| !expected_crates.contains(c.as_str()))
        .collect();
    let missing_dirs: Vec<_> = expected_crates
        .iter()
        .filter(|c| !actual_crates.contains(**c))
        .collect();
    if !extra_dirs.is_empty() {
        errors.push(format!(
            "crates/ contains directories not in EXPECTED_GRAPH: {extra_dirs:?}"
        ));
    }
    if !missing_dirs.is_empty() {
        errors.push(format!(
            "EXPECTED_GRAPH lists crates with no `crates/<name>/` directory: {missing_dirs:?}"
        ));
    }

    for (crate_name, expected_deps) in EXPECTED_GRAPH {
        let manifest = workspace_root
            .join("crates")
            .join(crate_name)
            .join("Cargo.toml");
        let actual = read_workspace_deps(&manifest)
            .unwrap_or_else(|e| panic!("failed to read {manifest:?}: {e}"));
        let expected: BTreeSet<&str> = expected_deps.iter().copied().collect();
        let actual: BTreeSet<String> = actual.into_iter().collect();
        let expected_owned: BTreeSet<String> = expected.iter().map(|s| (*s).to_string()).collect();

        let extra: Vec<_> = actual.difference(&expected_owned).collect();
        let missing: Vec<_> = expected_owned.difference(&actual).collect();

        if !extra.is_empty() {
            errors.push(format!(
                "crate `{crate_name}` declares workspace deps not in EXPECTED_GRAPH: {extra:?}"
            ));
        }
        if !missing.is_empty() {
            errors.push(format!(
                "crate `{crate_name}` is missing expected workspace deps: {missing:?}"
            ));
        }
    }

    assert!(
        errors.is_empty(),
        "architectural-rule R1 violated:\n  - {}",
        errors.join("\n  - ")
    );
}

#[test]
fn r2_expected_graph_is_acyclic() {
    // Kahn's algorithm: a graph has a cycle iff topo-sort cannot consume all nodes.
    let mut indegree: BTreeMap<&str, usize> = BTreeMap::new();
    let mut reverse: BTreeMap<&str, Vec<&str>> = BTreeMap::new();

    for (krate, _) in EXPECTED_GRAPH {
        indegree.entry(krate).or_insert(0);
        reverse.entry(krate).or_default();
    }
    for (krate, deps) in EXPECTED_GRAPH {
        for dep in *deps {
            *indegree.entry(krate).or_insert(0) += 1;
            reverse.entry(dep).or_default().push(krate);
        }
    }

    let mut queue: VecDeque<&str> = indegree
        .iter()
        .filter_map(|(k, &d)| (d == 0).then_some(*k))
        .collect();
    let mut consumed = 0usize;

    while let Some(k) = queue.pop_front() {
        consumed += 1;
        if let Some(parents) = reverse.get(k) {
            for parent in parents {
                let entry = indegree.get_mut(parent).expect("indegree entry");
                *entry -= 1;
                if *entry == 0 {
                    queue.push_back(parent);
                }
            }
        }
    }

    assert_eq!(
        consumed,
        EXPECTED_GRAPH.len(),
        "architectural-rule R2 violated: dependency graph contains a cycle"
    );
}

fn workspace_root() -> PathBuf {
    // CARGO_MANIFEST_DIR for ck_driver is `<repo>/src/rust/crates/ck_driver`.
    // The workspace root (where `Cargo.toml` lives) is two levels up.
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .and_then(Path::parent)
        .expect("workspace root")
        .to_path_buf()
}

/// Read a Cargo.toml manifest and return the names of workspace-internal
/// crates it depends on. "Workspace-internal" = declared via `path = "..."`.
///
/// Hand-rolled, no toml dependency: the format we write is uniform and
/// small. If the format drifts, this parser stops matching and the test
/// fails — which is the right outcome.
fn read_workspace_deps(manifest: &Path) -> Result<Vec<String>, std::io::Error> {
    let text = fs::read_to_string(manifest)?;
    let mut deps = Vec::new();
    let mut in_deps_section = false;

    for raw in text.lines() {
        let line = raw.trim();
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        if let Some(stripped) = line.strip_prefix('[') {
            // New section.
            in_deps_section = stripped.starts_with("dependencies]");
            continue;
        }
        if !in_deps_section {
            continue;
        }
        // Expect lines like: `ck_span = { path = "../ck_span" }`
        let Some((name, rest)) = line.split_once('=') else {
            continue;
        };
        let name = name.trim().trim_matches('"');
        // Workspace-internal deps always use `{ path = ... }`. Skip anything
        // else (registry deps, optional sub-keys, etc.).
        if rest.contains("path =") {
            deps.push(name.to_string());
        }
    }

    Ok(deps)
}

// -- R3 / R4 -----------------------------------------------------------------

/// Cap on per-file line count for any production or test `.rs` file
/// under `crates/*/src` or `crates/*/tests`. Tighten when refactoring
/// lowers the worst-case file size.
///
/// Slice 6 (2026-05-21): tightened from 1000 → 850 after extracting
/// `ck_lex::SyntaxKind`/`Token` into `syntax_kind.rs` and `ck_parser`
/// tests into a sibling `tests.rs`. New worst case is
/// `ck_lex/src/lib.rs` at 819 lines.
/// Slice 17 (2026-05-22): tightened from 850 → 840 after compressing
/// the slice index in `ck_parser/src/lib.rs` (the per-slice prose
/// duplicated the per-module docstrings). New worst case is
/// `ck_parser/src/lib.rs` at 840 lines.
/// Slice 22 (2026-05-22): tightened from 840 → 831 after replacing the
/// per-slice bullet list in `ck_parser/src/lib.rs` with a single
/// pointer to `docs/impl/slices.md` (the canonical place). New worst
/// case is `ck_parser/src/lib.rs` at 831 lines.
/// Slice 25 (2026-05-24): tightened from 831 → 828 after replacing the
/// duplicated diagnostic-code table in `ck_parser/src/lib.rs` with a
/// pointer to the canonical table in `docs/impl/03-parser.md` (same
/// one-canonical-place move as slice 22's slice index). New worst case
/// is `ck_lex/src/lib.rs` at 828 lines.
/// Slice 29 (2026-05-24): tightened from 828 → 783 after extracting the
/// `keyword_lookup` table from `ck_lex/src/lib.rs` into its own
/// `keywords.rs` module (needed to add the `receive` / `despawn` / `http`
/// actor keywords and the `<-` token without breaching the cap). New
/// worst case is `ck_lex/src/tests.rs` at 783 lines.
/// Bounded-collections slice (2026-05-28): widened from 783 → 784 for one
/// new `SizeBound` variant + its one-line doc in `ck_lex/src/syntax_kind.rs`
/// (the bounded-collections `( IntLit )` suffix on a `TypeExpr` per
/// [docs/types.md · Collections carry a maximum size](../../../../docs/types.md#collections-carry-a-maximum-size)).
/// Adding a new token/node kind is the natural growth direction for this
/// file; the variant cannot live elsewhere. New worst case is
/// `ck_lex/src/syntax_kind.rs` at 784 lines.
/// Type-declaration slice (2026-05-29): widened from 784 → 800 for the six
/// new `SyntaxKind` variants the five-keyword carve-up needs — two keyword
/// tokens (`Type`, `Newtype`) and four node kinds (`TypeAliasDecl`,
/// `NewtypeDecl`, `WhereClause`, `WithExpr`) — plus their (deliberately
/// terse) docs in `ck_lex/src/syntax_kind.rs`. New token/node kinds are the
/// file's natural growth direction and cannot live elsewhere; the docs were
/// trimmed to land the file at exactly the cap. New worst case is
/// `ck_lex/src/syntax_kind.rs` at 800 lines.
/// `SizeBound` retirement (2026-05-29): tightened from 800 → 798 after
/// removing the `SizeBound` variant + its doc from `ck_lex/src/syntax_kind.rs`.
/// The bounded-collection `( IntLit )` suffix (`List<Int>(12)`) was retired
/// in favour of the canonical type-level argument form (`List<Int, 12>` — the
/// `size` named lowercase parameter filled like any generic argument), so the
/// dedicated node, its `parse_size_bound` reader, and E0113/E0114 are gone.
/// New worst case is still `ck_lex/src/syntax_kind.rs` at 798 lines.
/// Widened from 798 → 805 (2026-06-04) as two front-end slices landed together,
/// each adding genuinely new functionality that cannot live elsewhere:
///   - TY7 front-end (ai/ai-8178): the `TypeTestExpr` node kind (value-position
///     `is` / `is not`). A new node kind is the catalogue's natural growth
///     direction; the operator lowering that grew with it was *split* into
///     `ck_resolve/src/lower/operators.rs` rather than inflating `lower/mod.rs`,
///     so only the unavoidable enum growth touches the cap.
///   - Module-prose lexing (ai/ai-dabc): the `"""…"""` token added the
///     `ProseBlock` variant to `syntax_kind.rs` and the `scan_prose_block` /
///     `at_triple_quote` scanner pair to `ck_lex/src/lib.rs` (the lexer core,
///     where every literal scanner lives).
///
/// `syntax_kind.rs` took both growths and `lib.rs` took the scanner, so they
/// tied at 805 lines.
///
/// Constructor-head resolution (2026-06-04): widened from 805 → 813 for
/// `ck_resolve/src/bodies.rs`, which gained `resolve_record` — the N4 dispatch
/// arm that resolves a record literal's head type path as a *constructor*
/// (`Error::OutOfMemory {}`) rather than a value (the qualified-path closure
/// reconcile exposed this gap). Body-resolution dispatch is the file's natural
/// home (the path-narrow half lives in `paths.rs::resolve_constructor_path`).
/// Field-`= default` sliver (2026-06-04): tightened 813 → 807. The TY6
/// field-default slice added the span-keyed default side-channel to
/// `ck_resolve/src/bodies.rs`; rather than grow that file past the cap, its
/// body-resolution tests moved to a sibling `bodies/tests.rs`, dropping it to
/// 631 lines. The new worst case is `ck_syntax/src/ast.rs` at 807 lines.
/// `ast.rs` split (2026-06-05): the actor-declaration projections (`ActorDecl`
/// and its slots) and the bundled test/mock-block projections (`TestBlock`,
/// `StateField`, …) moved to sibling `ast/actors.rs` (218) and `ast/mock.rs`
/// (186) child modules, dropping `ast.rs` to 450 lines. The cap stays 807
/// because two files remain tied at it: `ck_syntax/src/bodies.rs` (an
/// expression-AST projection collection that splits the same way) and
/// `ck_lex/src/syntax_kind.rs` (a single `enum SyntaxKind` — the true ceiling,
/// not splittable across files without restructuring the kind set). Tighten
/// only once *both* drop below the new worst case.
/// Intrinsic-body slice (2026-06-30): widened 807 → 809. The `= intrinsic`
/// floor-fn body form adds two variants (`Intrinsic` keyword, `IntrinsicBody`
/// node) to the non-splittable `ck_lex/src/syntax_kind.rs` kind registry — which
/// *must* grow with every new production — taking it to 809; and one essential
/// `IntrinsicBody` exclusion line to `ck_syntax/src/bodies.rs`'s `signature_shape`
/// (so a header's bodyless `fn` still matches its `= intrinsic` impl under N5),
/// taking that cap-tied file to 809 too. The two new `FnDecl` accessors moved to
/// a sibling `fn_intrinsic.rs` to hold the growth to the one unavoidable line.
/// Tighten once either file drops below 809.
/// `MA3a` (2026-07-03): tightened 809 → 807. The closure-global may-raise
/// threading tipped `ck_driver/src/compile/fn_main.rs` over the cap, so the
/// FS3 cross-module fixpoint split to a sibling `compile/cross_module.rs`
/// (~269) — `fn_main.rs` dropped to ~566, and the prior 809-tied files
/// (`syntax_kind.rs`, `bodies.rs`) have since shrunk to 806/785, leaving
/// `ck_lex/src/lib.rs` the worst case at 807. Tighten when it drops.
/// `<Actor>::spawn()` front end (2026-07-07): widened 807 → 811. Three
/// cap-tied files each took unavoidable growth from the new spawn expression —
/// `ck_lex/src/syntax_kind.rs` gained the one `SpawnExpr` node kind (→811, the
/// new worst case) and `ck_types/src/lib.rs` gained the `actor_spawn` +
/// `spawn_sig` module declarations and the `SpawnSigTable` export (→810); the
/// parse / resolve / typecheck logic itself landed in new under-cap files
/// (`ck_types/src/{actor_spawn,spawn_sig}.rs`, `ck_parser`'s `parse_spawn_tail`
/// / `parse_path_or_spawn`). Tighten when either cap-tied file drops.
/// Floor.ck scalar-leaf grammar (slice 1/2, 2026-07-11): widened 811 → 815.
/// The cap-tied `ck_lex/src/syntax_kind.rs` gained the two `LeafAttrs` /
/// `LeafAttr` CST node kinds for the scalar-leaf machine-attribute block
/// (`newtype i8 { size: 8, signed: true, float: false }`) — the same
/// unavoidable central-enum growth the `SpawnExpr` widening above took, the
/// variants cannot live elsewhere. The parse / accessor logic itself landed in
/// existing under-cap files (`ck_parser`'s `parse_leaf_attrs`, `ck_syntax`'s
/// `type_decls.rs` / `fn_intrinsic.rs`). Tighten when the file drops.
/// `let mut` locals (2026-07-18): widened 815 → 822 for the `mut`-marker
/// thread through two cap-tied front-end files — `ck_syntax/src/bodies.rs`
/// (`LetStmt::is_mut`) and `ck_resolve/src/lower/mod.rs` (the `let mut` → HIR
/// `Let { mutable }` lowering). The substance (E0746 + the store-law slot
/// lowering, `ck_lower::state_lower`) landed in under-cap files. Tighten when
/// either drops.
/// Const-parameterised impl generics (OQ#25, 2026-07-19): widened 822 → 840 for
/// three irreducible cap-tied additions — the `SyntaxKind::GenericValueExpr` node
/// (`ck_lex/src/syntax_kind.rs`, a flat enum), the `Walker::const_eval` field +
/// threading (`ck_types/src/check.rs`), and this harness file itself (the new
/// content-free-engine rule R8 in `mod values` plus its two R4 allow-list
/// entries). The slice's bulk landed in new under-cap files (`const_eval.rs`,
/// `lift/impl_head.rs`). Tighten when the worst file drops.
/// Newtype convention (`v.value` / `N(r)`, 2026-07-19): 840 → 845, driven by this
/// arch file (this justification) and the `string_value` `RUNTIME_TESTED` row
/// (`runtime_registry.rs` — an allow-list that GROWS one justified row per corpus
/// stone). The type-stage ctor fork and the lowering both landed under cap
/// (dispatch extracted to `newtype_ctor.rs::synth_call_ctor`; lowering in the new
/// `newtype_lower.rs`). Tighten when the worst file drops.
/// Literal engine front-end (slice 8-pre, 2026-07-19): 845 → 850, driven by
/// `ck_lex/src/syntax_kind.rs` — three irreducible flat-enum additions (the
/// `PatternLit` token + `TraitConst` / `ImplConst` node kinds) in a file that
/// is deliberately one enum. The rest landed under cap. Tighten when it drops.
// sizeof slice (2026-07-22): 850 → 865 for `ck_resolve/bodies.rs`; RETIRED, it is
// 779 today. Body-allocation sizes (2026-08-10): 865 → 862 = THIS file, the worst
// case once `desugar.rs` (901 → 715) and driver `lib.rs` (875 → 796) were SPLIT.
const MAX_FILE_LOC: usize = 862;

/// Per-crate file-LoC ratchets, tighter than [`MAX_FILE_LOC`]; a crate absent
/// here uses the global cap. Entries must be at or below the global cap (the
/// tests enforce this so an override can never *loosen*).
///
/// LC0 crate split (2026-07-02): `ck_lower` (the HIR → Floor IR pass) and
/// `ck_codegen` (the Cranelift backend, moved out of `ck_lower`) each ratchet
/// at their worst-case file at the split — `ck_lower/src/floor_ir.rs` at 424,
/// `ck_codegen/src/mock_state.rs` at 694. Tighten a row when refactoring
/// shrinks that crate's worst file.
/// LC2 Floor-core scalar spine (2026-07-02): the pass GREW the desugaring it
/// took from codegen — `ck_lower` widened 424 → 609 (worst: `lower.rs`, the
/// literal-folding / operator-selection / block-flattening walk; the match
/// decision tree already split to `lower/match_lower.rs`). `ck_codegen`
/// ratcheted DOWN 694 → 677 (worst: `lib.rs`, the mechanical CFG walker;
/// `match_expr.rs` deleted, `mock_state.rs` split its layout tier to
/// `mock_layout.rs`).
/// LC3 memory primitives (2026-07-02): both tightened — `ck_codegen` 677 → 652
/// (`record.rs` DELETED; residual value/memory emit split to `value.rs`;
/// worst stays `lib.rs`) and `ck_lower` 609 → 549 (the record desugaring went
/// to `lower/record_lower.rs`, the frame law to `layout.rs`, `LowerError` to
/// `lower/error.rs`, the builder to `floor_ir/builder.rs`; worst: `lower.rs`).
/// LC4 lists + String `+` (2026-07-02): `ck_codegen` ratcheted DOWN 652 → 585
/// (`concat.rs` DELETED, `list.rs` shrank to the mock residue, the entry
/// emitters split from `lib.rs` to `entry.rs`; worst: `mock_state.rs`).
/// `ck_lower` held at 549 (the list/concat desugarings went to
/// `lower/list_lower.rs` / `lower/str_lower.rs`, the synthetic-local walk to
/// `lower/synthetic.rs`; worst: `floor_ir.rs`, exactly at the cap).
/// LC5 payload variants (2026-07-02): both held — the desugaring landed in new
/// under-cap files (`lower/facts.rs`, `lower/payload_lower.rs`, the payload
/// goldens in `tests/lowering_payload.rs`) and `ck_codegen` did not change at
/// all (a tagged record is a composition of the existing LC3 primitives).
/// LC6 monomorphization (2026-07-02): both held (the stamping landed in the
/// driver, the callee retarget in under-cap pass files).
/// LC7 indirect-call ABI (2026-07-02): `ck_lower` ratcheted DOWN 549 → 539 —
/// adding the `FuncAddr`/`CallIndirect`/`IndirectSig` tier pushed
/// `floor_ir.rs` over, so its statement tier split to `floor_ir/stmt.rs`
/// (mirroring `floor_ir/builder.rs`) and the crate's worst file is now
/// `lower.rs`. `ck_codegen` held (the mechanical emit landed in the new
/// under-cap `indirect.rs`; worst stays `mock_state.rs`).
/// LC10 raise + defer + trap (2026-07-02, rebased over LC6/LC7): `ck_lower`
/// 539 → 540 (worst: `floor_ir.rs`, which grew exactly the one new
/// `RaiseSlot` node — one line — on the LC7 post-split file; the desugaring
/// landed in new under-cap files `lower/raise_{facts,lower,prop}.rs` +
/// `lower/literals.rs`, and `lower.rs` SHRANK to ~446 by splitting its entry
/// fns to `lower/entry.rs`). `ck_codegen` widened 585 → 586 (worst:
/// `mock_state.rs`, +1 for `UnitMainBody`'s crash-sink field; the boundary
/// emit landed in the new under-cap `raise.rs`). Tighten either row when its
/// worst file shrinks.
/// FS5-Arena (2026-07-02): `ck_lower` 540 → 545 (worst: `floor_ir.rs`, which
/// grew exactly the one new `ArenaSlot` node + the honest re-scoping of
/// `Alloc`'s interim docs on the LC10 cap-tied file; the desugaring landed in
/// new under-cap files `lower/alloc_lower.rs` + `lower/arena_facts.rs` +
/// `arena_cell.rs`). `ck_codegen` held (the cell/install emit landed in the
/// new under-cap `arena.rs`).
/// FS-test (2026-07-02): `ck_lower` 545 → 550 (worst: `floor_ir.rs`, which
/// grew exactly the one new `TestSlot` node + its doc on the cap-tied file;
/// the desugaring landed in new under-cap files `lower/test_facts.rs` +
/// `lower/test_lower.rs` + `test_cell.rs`). `ck_codegen` 586 → 594 (worst:
/// `mock_state.rs`, which grew the FS-test `alloc_target` threading — the
/// `literal_only`/`init_region` retarget parameter — on the LC10 cap-tied
/// file; the cell emit and the byte loops landed in under-cap `testcell.rs`
/// / `leaf.rs`). Tighten either row when its worst file shrinks.
/// `<Actor>::spawn()` front end (2026-07-07): `ck_lower` 550 → 552 (worst:
/// `lower.rs`, which grew exactly the one `hir::ExprKind::Spawn` → honest
/// `SpawnUnsupported` match arm + its doc; the error variant itself landed in
/// the under-cap `lower/error.rs`). Tighten when `lower.rs` shrinks.
/// A3 = D3 cell-node collapse (2026-07-08, mechanism-only): the three
/// structurally-identical Floor-IR cell nodes (`RaiseSlot`/`ArenaSlot`/
/// `TestSlot`) collapsed into one generic `CellBase { symbol, size }` + one
/// codegen `cell::cell_addr` fn + one `value.rs` arm. `ck_lower` held (worst
/// stays `lower.rs` 552; `floor_ir.rs` 550 → 551, the one net line of the
/// `CellBase` doc replacing three variant docs). `ck_codegen` held (worst
/// stays `mock_state.rs` 594; the collapse SHRANK the crate — `testcell.rs`
/// deleted, the raise/arena cell fns folded into the new under-cap
/// `cell.rs` — but the worst file is untouched, so the cap cannot ratchet yet).
const CRATE_FILE_LOC_CAPS: &[(&str, usize)] = &[("ck_codegen", 594), ("ck_lower", 552)];

/// Cap on per-function line count (signature line through closing `}`,
/// inclusive). Tighten when refactors lower the worst-case function.
// sizeof slice (2026-07-22): 80 → 100 for `collect_mem_types` (the `sizeof` fold
// branch folded into the FS4 width walk). TEMPORARY — extract the fold into its
// own fn in the actors-pure cleanup pass and ratchet back down.
const MAX_FN_LOC: usize = 100;

/// Per-crate fn-LoC ratchets; same override-only-tightens rule as
/// [`CRATE_FILE_LOC_CAPS`]. LC0 crate split (2026-07-02): each side ratchets at
/// its worst-case function at the split — `ck_lower::lower::lower_expr` at 76,
/// `ck_codegen::emit_fn_main_object` at 75.
/// LC2 (2026-07-02): both tightened to the new measured worsts — 73/73
/// (`ck_lower::lower::lower_expr`, `ck_codegen::record::emit_scalar_value`).
/// LC3 (2026-07-02): tightened again to 72/71 (`ck_codegen`'s worst is now
/// `test_object::emit_tests_object`; `ck_lower`'s is `match_lower::lower_match`
/// — `lower_expr` shrank as its record arms moved to `record_lower`).
/// LC4 (2026-07-02): both held at the measured worst — `ck_codegen` 72
/// (`emit_tests_object`, unchanged) and `ck_lower` 71 (`lower_expr` and
/// `lower_match` both sit exactly at it; the new list/concat desugarings all
/// landed below the cap).
/// LC5 (2026-07-02): both held — `lower_expr`'s new variant arms were
/// extracted to `payload_lower::{lower_ref_expr,lower_call_expr}` so it stays
/// exactly at 71; `ck_codegen` untouched.
/// LC6/LC7 (2026-07-02): both held — the LC6 stamping lives in the driver
/// (`resolve_fn_main` / `collect_user_fns` split under the global cap there),
/// and the LC7 emit arms (`indirect.rs`) all land well below the caps.
const CRATE_FN_LOC_CAPS: &[(&str, usize)] = &[("ck_codegen", 72), ("ck_lower", 71)];

/// The file-LoC cap for `crate_name`: its [`CRATE_FILE_LOC_CAPS`] row, else the
/// global [`MAX_FILE_LOC`].
fn file_loc_cap(crate_name: &str) -> usize {
    CRATE_FILE_LOC_CAPS
        .iter()
        .find(|(c, _)| *c == crate_name)
        .map_or(MAX_FILE_LOC, |&(_, cap)| cap)
}

/// The fn-LoC cap for `crate_name`: its [`CRATE_FN_LOC_CAPS`] row, else the
/// global [`MAX_FN_LOC`].
fn fn_loc_cap(crate_name: &str) -> usize {
    CRATE_FN_LOC_CAPS
        .iter()
        .find(|(c, _)| *c == crate_name)
        .map_or(MAX_FN_LOC, |&(_, cap)| cap)
}

/// Functions exempt from R4. Each entry is `(crate, relative_path, fn_name)`
/// with a comment explaining why splitting would harm clarity. New entries
/// must be justified in code review per the project allow-list policy.
const R4_ALLOWLIST: &[(&str, &str, &str)] = &[
    // egui pane builder: long nested `ui.X().Y()` chains are idiomatic for
    // egui; splitting just to satisfy a line count would scatter UI state.
    ("ck_playground", "src/panes/module_header.rs", "render"),
    // `LowerError`'s Display impl: one `write!` arm per error variant — the
    // match GROWS with the enum by design (MA1.1's `LoopUnsupported` tipped
    // it over), and splitting the match would scatter the variant messages
    // away from the enum they explain.
    ("ck_lower", "src/lower/error.rs", "fmt"),
    // The synthesis dispatcher: one delegating arm per HIR `ExprKind` — the
    // match GROWS with the HIR by design (MA3c-2a's `WithMut` tipped it
    // over) and every arm already delegates to a routed helper; splitting
    // the dispatch would hide which kinds are typed.
    ("ck_types", "src/check.rs", "synth_uncached"),
    // Per-decl body-check dispatch (one arm per decl kind); the const-eval
    // provider thread (OQ#25) tipped it over — splitting scatters the wiring.
    ("ck_types", "src/driver.rs", "check_decl"),
    // A coherence-resolver unit test whose fixture grew by the const-eval-context
    // setup the resolver now takes (OQ#25); a test body reads best whole. Moved
    // from `src/coherence.rs` to the sibling `src/coherence_tests.rs` (R-det
    // slice, 2026-08-10) when that file's test module was split out to hold
    // `coherence.rs` under its R3 cap — a path correction, not a new exemption.
    (
        "ck_types",
        "src/coherence_tests.rs",
        "non_primary_type_parameter_binds_from_the_impl_arguments",
    ),
];

#[test]
fn r3_no_file_exceeds_loc_cap() {
    // Override hygiene: a per-crate cap that exceeds the global cap would be a
    // loosening disguised as a ratchet.
    for (krate, cap) in CRATE_FILE_LOC_CAPS {
        assert!(
            *cap <= MAX_FILE_LOC,
            "CRATE_FILE_LOC_CAPS[{krate}] = {cap} exceeds MAX_FILE_LOC ({MAX_FILE_LOC})"
        );
    }
    let mut violations = Vec::new();
    for path in collect_crate_source_files(&workspace_root()) {
        let rel = path
            .strip_prefix(workspace_root())
            .unwrap_or(&path)
            .to_path_buf();
        let (crate_name, _) = split_crate_relative(&rel);
        let cap = file_loc_cap(&crate_name);
        let text =
            fs::read_to_string(&path).unwrap_or_else(|e| panic!("failed to read {path:?}: {e}"));
        let loc = text.lines().count();
        if loc > cap {
            violations.push(format!("{}: {loc} lines (cap {cap})", rel.display()));
        }
    }
    assert!(
        violations.is_empty(),
        "architectural-rule R3 violated (file LoC cap):\n  - {}\n\n\
         Resolve by: (a) splitting the file, (b) raising MAX_FILE_LOC with \
         justification, or (c) removing dead code.",
        violations.join("\n  - ")
    );
}

#[test]
fn r4_no_function_exceeds_loc_cap() {
    // Override hygiene — see r3_no_file_exceeds_loc_cap.
    for (krate, cap) in CRATE_FN_LOC_CAPS {
        assert!(
            *cap <= MAX_FN_LOC,
            "CRATE_FN_LOC_CAPS[{krate}] = {cap} exceeds MAX_FN_LOC ({MAX_FN_LOC})"
        );
    }
    let allowed: BTreeSet<(String, String, String)> = R4_ALLOWLIST
        .iter()
        .map(|(c, p, n)| ((*c).to_string(), (*p).to_string(), (*n).to_string()))
        .collect();
    let mut violations = Vec::new();
    let mut seen_allowed: BTreeSet<(String, String, String)> = BTreeSet::new();

    for path in collect_crate_source_files(&workspace_root()) {
        let rel = path
            .strip_prefix(workspace_root())
            .unwrap_or(&path)
            .to_path_buf();
        let (crate_name, crate_rel) = split_crate_relative(&rel);
        let cap = fn_loc_cap(&crate_name);
        let text =
            fs::read_to_string(&path).unwrap_or_else(|e| panic!("failed to read {path:?}: {e}"));
        for (name, start, end) in find_function_bodies(&text) {
            let key = (
                crate_name.clone(),
                crate_rel.to_string_lossy().into_owned(),
                name.clone(),
            );
            let loc = end - start + 1;
            if allowed.contains(&key) {
                seen_allowed.insert(key);
                continue;
            }
            if loc > cap {
                violations.push(format!(
                    "{}:{start} fn `{name}`: {loc} lines (cap {cap})",
                    rel.display()
                ));
            }
        }
    }

    assert!(
        violations.is_empty(),
        "architectural-rule R4 violated (function LoC cap):\n  - {}\n\n\
         Resolve by: (a) extracting helpers, (b) adding a justified entry to \
         R4_ALLOWLIST, or (c) raising MAX_FN_LOC with justification.",
        violations.join("\n  - ")
    );

    // Allow-list hygiene: every entry must correspond to a real function,
    // otherwise the exemption is silently stale and protects nothing.
    let stale: Vec<_> = allowed.difference(&seen_allowed).collect();
    assert!(
        stale.is_empty(),
        "R4_ALLOWLIST has stale entries (no matching function found): {stale:?}"
    );
}

/// The value-type ABI path (`user_fn.rs` + `value.rs` + `call.rs`) R5 forbids from
/// branching on a type NAME (FC-a: shape/width from settled `TypeId` snapshots,
/// never `== "String"`; `call.rs` joined when `str_abi_word` retired to CkLang).
const R5_ABI_PATH: &[&str] = &[
    "ck_codegen/src/user_fn.rs",
    "ck_codegen/src/value.rs",
    "ck_codegen/src/call.rs",
];

/// R5: the value-type ABI path selects on **shape/width, never a type name**
/// (`plan_values_02.md` §4/§4a; FC-a). A string literal that is a bare
/// identifier — `"String"`, `"Int"`, a record name — is the tell of a
/// `match type_name` selection, which the `TypeId`-keyed law deletes. This scans
/// the ABI-path files' **code** (comments and non-string tokens ignored) and
/// fails on any identifier-shaped string literal. Red-proof: injecting
/// `ty == "String"` into `abi_types` makes this fail; removing it restores green.
#[test]
fn r5_abi_path_selects_on_shape_never_a_type_name() {
    let root = workspace_root();
    let mut violations = Vec::new();
    for rel in R5_ABI_PATH {
        let path = root.join("crates").join(rel);
        let src = fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {rel}: {e}"));
        for lit in scan::code_string_literals(&src) {
            if scan::is_bare_identifier(&lit) {
                violations.push(format!("  - {rel}: type-name string literal {lit:?}"));
            }
        }
    }
    assert!(
        violations.is_empty(),
        "architectural-rule R5 violated (ABI path branches on a type name):\n{}",
        violations.join("\n")
    );
}

/// The mixed-union **arena-copy** path FC-b deleted — banned from ever
/// reappearing in any crate's `src/`. `lower_union_return` copied a returned
/// union frame into the arena and returned its base pointer (the C-pointer
/// antipattern the value-type ABI refutes); `copy_union_frame` / `copy_union_words`
/// copied an argument frame; `union_width_of` fed them. FC-b crosses a mixed
/// union BY VALUE at the codegen boundary — the record word-list law
/// (`emit_call_arg` flatten / `bind_params` repack / `ReturnMode::ValueWords`) —
/// so these helpers are gone for good, never re-homed. (This test file names
/// them in the const above; R6 scans only `src/`, so its own text is exempt.)
const R6_DELETED_UNION_COPY_SYMBOLS: &[&str] = &[
    "lower_union_return",
    "copy_union_frame",
    "copy_union_words",
    "union_width_of",
];

/// R6: the deleted union arena-copy path stays dead (FC-b). Scans every crate's
/// `src/` for the banned symbol names; any reappearance — a re-declaration, a
/// re-homed call — fails. Red-proof: reintroducing `fn copy_union_frame` (or a
/// call to it) in a `src/` file makes this fail; removing it restores green.
#[test]
fn r6_deleted_union_arena_copy_path_stays_dead() {
    let root = workspace_root();
    let mut src_files = Vec::new();
    for (crate_name, _) in EXPECTED_GRAPH {
        collect_rs_files(
            &root.join("crates").join(crate_name).join("src"),
            &mut src_files,
        );
    }
    let mut violations = Vec::new();
    for path in &src_files {
        let text =
            fs::read_to_string(path).unwrap_or_else(|e| panic!("failed to read {path:?}: {e}"));
        for banned in R6_DELETED_UNION_COPY_SYMBOLS {
            if text.contains(banned) {
                let rel = path.strip_prefix(&root).unwrap_or(path);
                violations.push(format!(
                    "  - {}: banned union arena-copy symbol `{banned}`",
                    rel.display()
                ));
            }
        }
    }
    assert!(
        violations.is_empty(),
        "architectural-rule R6 violated (deleted union arena-copy path reappeared):\n{}",
        violations.join("\n")
    );
}

fn collect_crate_source_files(workspace_root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for (crate_name, _) in EXPECTED_GRAPH {
        let crate_root = workspace_root.join("crates").join(crate_name);
        collect_rs_files(&crate_root.join("src"), &mut out);
        collect_rs_files(&crate_root.join("tests"), &mut out);
    }
    out.sort();
    out
}

fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_rs_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

fn split_crate_relative(rel: &Path) -> (String, PathBuf) {
    // rel looks like `crates/<crate>/src/.../foo.rs`. Pull out the crate
    // segment and return the remainder (`src/.../foo.rs`).
    let mut comps = rel.components();
    let _crates = comps.next();
    let crate_seg = comps
        .next()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .unwrap_or_default();
    let remainder: PathBuf = comps.as_path().to_path_buf();
    (crate_seg, remainder)
}
