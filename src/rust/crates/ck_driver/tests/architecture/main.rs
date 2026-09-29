//! Architectural-rule tests, enforced as a unit test per the project quality
//! gates (principles.md · "Quality rules, non-negotiable").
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
//!   R11: every directory in `TOTAL_LOC_RATCHETS` matches its pinned TOTAL
//!       line count EXACTLY (`mod caps`). R3 caps the worst FILE, which a
//!       split satisfies while the tree grows; this is the number that
//!       measures the growth. Asserted both directions, the `CELL_COUNT` /
//!       M1-M2 pattern: over is growth, under is a shrink the commit failed
//!       to lock in. Rows move DOWN only.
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
//!   M1/M2: the condemned-allocation inventory (`mod alloc`, CLAUDE.md §1,
//!       `plan_determinism.md` DET-1/DET-6, owner 2026-08-13) — every CkLang
//!       call site of `Alloc::{os_acquire,alloc,os_release}` /
//!       `Arena::{alloc,install}` and every Rust locate-by-name seam onto them
//!       is pinned file → count, asserted both directions. The slot model is
//!       the only legal end state, so the inventory may only SHRINK: a new site
//!       fails, and a retired one fails until the pin is lowered with it.
//!   G1/G2: the two DSL form sets are CLOSED (`mod grammar`,
//!       `plan_grammar.md` §2b) — `Grammar.ckx`'s bounded-CF `GForm` /
//!       `TokenClass` / production set, and `LiteralDSL.ck`'s bounded-regular
//!       `Form` / `Marker` / `CharClass` set. A new form is a variant in the
//!       CkLang content AND an arm in the generic engine; neither may drift
//!       ahead of the other.
//!   R9: the killed inverted supervisor topology stays dead (`mod actors`,
//!       owner 2026-07-24) — the Supervisor is an ordinary actor started by
//!       Bootstrap; no bespoke `begin`/`finish`/free-`start` surface, no
//!       generated child-births-its-parent call.
//!   S1: a `ck_types::TypeSize` is only ever CONSTRUCTED inside
//!       `crates/ck_types/src/arena_size/` (`mod sizes`) — the machine-readable
//!       form of the retired `LIST_HANDLE_BYTES` lesson. A size born outside
//!       the one walk is a second answer, and the second answer is the one that
//!       goes stale. `S1_ALLOWED_FILES` carries the exemptions, each with its
//!       one-line justification, checked both directions.
//!   R12: every `#[allow]`/`#[expect]` lint suppression carries a written
//!       justification (`mod lints`, the global allow-list policy) — a
//!       `reason = "…"` field or an adjacent plain `//` comment; an
//!       unjustified site fails, and a sanctioned justification form no site
//!       uses any more fails as a stale detection arm.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};

/// The comment-/string-aware `fn`-body scanner R4 measures with.
mod scan;
use scan::find_function_bodies;

/// The R3 / R4 size caps + their ratchet history; split to a sibling module so
/// the log can grow without pushing this file over the cap it enforces.
mod caps;
use caps::{
    CRATE_FILE_LOC_CAPS, CRATE_FN_LOC_CAPS, MAX_FILE_LOC, MAX_FN_LOC, R4_ALLOWLIST, file_loc_cap,
    fn_loc_cap,
};

/// R9 (actors, owner 2026-07-24) — the killed inverted supervisor topology
/// stays dead; split to a sibling module to hold this file under its own R3 cap.
mod actors;
/// M1/M2 (`plan_determinism.md` DET-1/DET-6, owner 2026-08-13) — the frozen,
/// shrink-only condemned-allocation inventory; split to a sibling module so the
/// pinned table can shrink without touching this file.
mod alloc;
mod door;
/// The F1/F2 floor-confinement + closed-registry rules (slice 1) — split to a
/// sibling module to hold this file under its own R3 cap.
mod floor;
/// G1/G2 (`plan_grammar.md` §2b) — the closed DSL form-set pins: `Grammar.ckx`'s
/// bounded-CF set and `LiteralDSL.ck`'s bounded-regular one. Split to a sibling
/// module to hold this file under its own R3 cap.
mod grammar;
/// The DSL content-unit readers G1/G2 share with the Stage-1 harness
/// (`tests/grammar_stage1.rs`) — a `tests/` subdirectory module, compiled into
/// both binaries, so the two gates read the same bytes.
#[path = "../grammar_dsl/mod.rs"]
mod grammar_dsl;
/// R12 (the global allow-list policy, CLAUDE.md §3) — every `#[allow]` /
/// `#[expect]` suppression carries its written justification; split to a
/// sibling module to hold this file under its own R3 cap.
mod lints;
/// L1 (`redesign_lists.md` V1) — a list's descriptor words are read only in
/// the list tier, so an element load, an element store and a length read have
/// one path.
mod lists;
mod literals; // front-end floor-drift lock (`plan_literals` §0)
/// O1/O2 (operators B1, `plan_operators.md` §6.1) — the parser holds no
/// hard-coded operator symbol/precedence/fixity; split to a sibling module to
/// hold this file under its own R3 cap.
mod operators;
mod primitives;
/// S1 (the `LIST_HANDLE_BYTES` lesson, `ck_types::arena_size`'s header) — a
/// `TypeSize` is only ever constructed inside the size walk's own directory, so
/// a second size answer cannot form beside the first.
mod sizes;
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
            "ck_effects",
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
    // ck_parser (operators B2): the desugar reads the parser's settled operator
    // table. ck_effects: the row law's INPUT TYPES (`rows::WrittenRow`) live with
    // the law that reads them, so the row collection produces them directly
    // instead of a parallel shape the driver would have to convert — one
    // definition of "a written row", which is the point.
    (
        "ck_resolve",
        &[
            "ck_diag",
            "ck_effects",
            "ck_hir",
            "ck_parser",
            "ck_span",
            "ck_syntax",
        ],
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
