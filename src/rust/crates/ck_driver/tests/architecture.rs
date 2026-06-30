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

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};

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
            "ck_rt",
            "ck_span",
            "ck_syntax",
            "ck_types",
        ],
    ),
    ("ck_db", &[]),
    ("ck_diag", &["ck_span"]),
    // Standalone docs-tree link gate; std-only, no workspace deps by design.
    ("ck_docs_linkchecker", &[]),
    // The driver hosts the `ck check <path>` CLI: it runs the front-end
    // (lex/parse/syntax → ck_resolve + ck_hir) over a file and renders the
    // diagnostics. It also exposes the order-1 actor-spawn path (`app::run_actor`,
    // exercised by the corpus tests) — hence the ck_rt edge. The F2 codegen path
    // links the object `ck_lower` emits against the `ck_rt` static library into a
    // runnable binary (`link::link_executable`) — hence the ck_lower edge. The F3
    // `ck run` path compiles a real `.ck` file end-to-end, driving the type-check
    // cascade (signature lift + table builders + check_fn_body) to produce the
    // typed HIR + `TypeckResults` that F1 lowering needs — hence the ck_types edge.
    (
        "ck_driver",
        &[
            "ck_cktest",
            "ck_diag",
            "ck_hir",
            "ck_lex",
            "ck_load",
            "ck_lower",
            "ck_parser",
            "ck_resolve",
            "ck_rt",
            "ck_span",
            "ck_syntax",
            "ck_types",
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
    // The lowering crate (slice F1): the Floor IR scaffold + the near-identity
    // `HIR → Floor IR` pass. It consumes the typed HIR (`ck_hir` tree +
    // `ck_types::TypeckResults`) and produces a fresh owned Floor IR tree; it
    // carries source spans (`ck_span`) node-for-node. No Cranelift yet — F2
    // takes the Floor IR and emits a binary. See docs/impl/lowering/.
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
    ("ck_resolve", &["ck_diag", "ck_hir", "ck_span", "ck_syntax"]),
    // The runtime floor: root supervisor, single-carrier event loop, safe arena,
    // MetaStream, RuntimeState. Order 1 was std-only; the AssertEvaluated /
    // test-lifecycle event variants carry a source `Span` in their `site` field
    // — hence the ck_span edge. These variants are the meta-substrate contract
    // the codegen path (lowering → Cranelift → run) will emit; nothing produces
    // them today. See docs/impl/runtime/substrate-and-supervisor.md.
    ("ck_rt", &["ck_span"]),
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
const MAX_FILE_LOC: usize = 809;

/// Cap on per-function line count (signature line through closing `}`,
/// inclusive). Tighten when refactors lower the worst-case function.
const MAX_FN_LOC: usize = 80;

/// Functions exempt from R4. Each entry is `(crate, relative_path, fn_name)`
/// with a comment explaining why splitting would harm clarity. New entries
/// must be justified in code review per the project allow-list policy.
const R4_ALLOWLIST: &[(&str, &str, &str)] = &[
    // `# page:` / `# expected:` / `# tests` directive parser; the state-
    // machine cursor invariant is clearer as one body than as per-directive
    // handlers sharing mutable state via &mut params.
    ("ck_cktest", "src/lib.rs", "parse"),
    // egui pane builder: long nested `ui.X().Y()` chains are idiomatic for
    // egui; splitting just to satisfy a line count would scatter UI state.
    ("ck_playground", "src/panes/module_header.rs", "render"),
];

#[test]
fn r3_no_file_exceeds_loc_cap() {
    let mut violations = Vec::new();
    for path in collect_crate_source_files(&workspace_root()) {
        let text =
            fs::read_to_string(&path).unwrap_or_else(|e| panic!("failed to read {path:?}: {e}"));
        let loc = text.lines().count();
        if loc > MAX_FILE_LOC {
            violations.push(format!(
                "{}: {loc} lines (cap {MAX_FILE_LOC})",
                path.strip_prefix(workspace_root())
                    .unwrap_or(&path)
                    .display()
            ));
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
            if loc > MAX_FN_LOC {
                violations.push(format!(
                    "{}:{start} fn `{name}`: {loc} lines (cap {MAX_FN_LOC})",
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

/// Locate every `fn NAME ... { ... }` body in `src`. Returns
/// `(name, start_line, end_line)` triples where lines are 1-based and
/// `end_line` is the line of the closing `}`.
fn find_function_bodies(src: &str) -> Vec<(String, usize, usize)> {
    let braces = extract_brace_events(src);
    let mut out = Vec::new();
    let lines: Vec<&str> = src.lines().collect();

    for (i, line) in lines.iter().enumerate() {
        let lineno = i + 1;
        let Some(name) = strip_fn_signature_prefix(line) else {
            continue;
        };
        // Find the first `{` event at or after this line. That's the
        // function body's opening brace (signatures with multi-line
        // where-clauses still hit the next `{`).
        let Some(open_idx) = braces.iter().position(|(l, c)| *l >= lineno && *c == '{') else {
            continue;
        };
        // Walk forward tracking depth until we close the body brace.
        let mut depth: usize = 1;
        let mut end_line = braces[open_idx].0;
        for &(l, c) in &braces[open_idx + 1..] {
            match c {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        end_line = l;
                        break;
                    }
                }
                _ => {}
            }
        }
        out.push((name, lineno, end_line));
    }
    out
}

/// Return the function name if `line` (after leading whitespace and any
/// visibility / `async` / `unsafe` / `const` modifiers) starts with
/// `fn NAME`. Returns `None` for non-fn lines, including `fn` keyword
/// uses in trait-bound positions (`where F: Fn(...)`) which never sit
/// at the start of a line.
fn strip_fn_signature_prefix(line: &str) -> Option<String> {
    let mut rest = line.trim_start();
    // visibility: `pub` or `pub(crate)` / `pub(super)` / `pub(in path)`
    if let Some(r) = rest.strip_prefix("pub") {
        let r = if let Some(r2) = r.strip_prefix('(') {
            let close = r2.find(')')?;
            r2[close + 1..].trim_start()
        } else if r.starts_with(char::is_whitespace) {
            r.trim_start()
        } else {
            // `pub` followed by non-space and non-`(`: not a vis keyword.
            return None;
        };
        rest = r;
    }
    // optional modifiers — strip any of `async`, `unsafe`, `const`, `extern "..."`.
    loop {
        let next = if let Some(r) = rest.strip_prefix("async") {
            r.starts_with(char::is_whitespace).then(|| r.trim_start())
        } else if let Some(r) = rest.strip_prefix("unsafe") {
            r.starts_with(char::is_whitespace).then(|| r.trim_start())
        } else if let Some(r) = rest.strip_prefix("const") {
            r.starts_with(char::is_whitespace).then(|| r.trim_start())
        } else if let Some(r) = rest.strip_prefix("extern") {
            r.starts_with(char::is_whitespace).then(|| r.trim_start())
        } else {
            None
        };
        match next {
            Some(s) => rest = s,
            None => break,
        }
    }
    let rest = rest.strip_prefix("fn")?;
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let rest = rest.trim_start();
    let end = rest
        .find(|c: char| !(c.is_alphanumeric() || c == '_'))
        .unwrap_or(rest.len());
    if end == 0 {
        return None;
    }
    Some(rest[..end].to_string())
}

/// Stream every `{` / `}` byte that is *real Rust code* — i.e. not
/// inside a comment, string, raw string, or char/byte-char literal.
/// Returns `(line_number, brace_char)` pairs, line numbers 1-based.
fn extract_brace_events(src: &str) -> Vec<(usize, char)> {
    let bytes = src.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    let mut line = 1usize;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'\n' {
            line += 1;
            i += 1;
        } else if let Some(n) = try_skip_line_comment(bytes, i) {
            i = n;
        } else if let Some((n, ln_inc)) = try_skip_block_comment(bytes, i) {
            i = n;
            line += ln_inc;
        } else if let Some((n, ln_inc)) = try_skip_raw_string(bytes, i) {
            i = n;
            line += ln_inc;
        } else if let Some((n, ln_inc)) = try_skip_string_literal(bytes, i) {
            i = n;
            line += ln_inc;
        } else if let Some(n) = try_skip_char_or_lifetime(bytes, i) {
            i = n;
        } else {
            if b == b'{' {
                out.push((line, '{'));
            } else if b == b'}' {
                out.push((line, '}'));
            }
            i += 1;
        }
    }
    out
}

/// `//...\n` line comment. Returns the offset past the comment (still on
/// the `\n`, so the outer loop increments `line`).
fn try_skip_line_comment(bytes: &[u8], at: usize) -> Option<usize> {
    if bytes[at] != b'/' || bytes.get(at + 1) != Some(&b'/') {
        return None;
    }
    let mut i = at + 2;
    while i < bytes.len() && bytes[i] != b'\n' {
        i += 1;
    }
    Some(i)
}

/// `/*...*/` block comment, nestable per Rust syntax. Returns the offset
/// past `*/` plus the number of newlines consumed.
fn try_skip_block_comment(bytes: &[u8], at: usize) -> Option<(usize, usize)> {
    if bytes[at] != b'/' || bytes.get(at + 1) != Some(&b'*') {
        return None;
    }
    let mut i = at + 2;
    let mut depth: usize = 1;
    let mut newlines = 0usize;
    while i < bytes.len() && depth > 0 {
        if bytes[i] == b'\n' {
            newlines += 1;
            i += 1;
        } else if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'*') {
            depth += 1;
            i += 2;
        } else if bytes[i] == b'*' && bytes.get(i + 1) == Some(&b'/') {
            depth -= 1;
            i += 2;
        } else {
            i += 1;
        }
    }
    Some((i, newlines))
}

/// Raw string `r"..."`, `r#"..."#`, ..., or byte-raw `br"..."` / `br#"..."#`.
fn try_skip_raw_string(bytes: &[u8], at: usize) -> Option<(usize, usize)> {
    let prefix = raw_string_prefix_len(bytes, at);
    if prefix == 0 {
        return None;
    }
    let hashes = prefix - if bytes[at] == b'b' { 2 } else { 1 };
    let mut i = at + prefix + 1; // past the opening `"`
    let mut newlines = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'\n' {
            newlines += 1;
            i += 1;
        } else if bytes[i] == b'"' {
            let mut k = i + 1;
            let mut close_h = 0;
            while k < bytes.len() && bytes[k] == b'#' && close_h < hashes {
                close_h += 1;
                k += 1;
            }
            if close_h == hashes {
                return Some((k, newlines));
            }
            i += 1;
        } else {
            i += 1;
        }
    }
    Some((i, newlines))
}

/// Regular `"..."` or byte string `b"..."` with `\X` escapes.
fn try_skip_string_literal(bytes: &[u8], at: usize) -> Option<(usize, usize)> {
    let mut i = at;
    if bytes[i] == b'b' && bytes.get(i + 1) == Some(&b'"') {
        i += 1;
    } else if bytes[i] != b'"' {
        return None;
    }
    i += 1; // past opening `"`
    let mut newlines = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'\n' {
            newlines += 1;
            i += 1;
        } else if bytes[i] == b'\\' && i + 1 < bytes.len() {
            if bytes[i + 1] == b'\n' {
                newlines += 1;
            }
            i += 2;
        } else if bytes[i] == b'"' {
            return Some((i + 1, newlines));
        } else {
            i += 1;
        }
    }
    Some((i, newlines))
}

/// Char literal `'X'` (or byte-char `b'X'`) vs lifetime `'ident`. A
/// char literal closes within a short window (`'\u{1F600}'` = 10 bytes);
/// anything longer is treated as a lifetime and only the apostrophe is
/// consumed.
fn try_skip_char_or_lifetime(bytes: &[u8], at: usize) -> Option<usize> {
    let start = if bytes[at] == b'\'' {
        at
    } else if bytes[at] == b'b' && bytes.get(at + 1) == Some(&b'\'') {
        at + 1
    } else {
        return None;
    };
    let limit = (start + 12).min(bytes.len());
    let mut j = start + 1;
    while j < limit {
        if bytes[j] == b'\\' && j + 1 < bytes.len() {
            j += 2;
        } else if bytes[j] == b'\n' {
            break;
        } else if bytes[j] == b'\'' {
            return Some(j + 1);
        } else {
            j += 1;
        }
    }
    // No closing quote within the window — treat as a lifetime: consume
    // just the apostrophe so the identifier letters lex normally.
    Some(start + 1)
}

/// If `bytes[at..]` begins a raw string literal (`r"`, `r#"`, `r##"`, ...,
/// or the byte-string variants `br"`, `br#"`), return the number of bytes
/// to skip to land on the opening `"`. Returns 0 otherwise.
///
/// Requires `at` to sit at a token boundary so identifiers like `breeze`
/// or `react` don't false-trigger detection.
fn raw_string_prefix_len(bytes: &[u8], at: usize) -> usize {
    if at > 0 {
        let prev = bytes[at - 1];
        if prev.is_ascii_alphanumeric() || prev == b'_' {
            return 0;
        }
    }
    let mut i = at;
    if i + 1 < bytes.len() && bytes[i] == b'b' && bytes[i + 1] == b'r' {
        i += 2;
    } else if i < bytes.len() && bytes[i] == b'r' {
        i += 1;
    } else {
        return 0;
    }
    while i < bytes.len() && bytes[i] == b'#' {
        i += 1;
    }
    if i < bytes.len() && bytes[i] == b'"' {
        i - at
    } else {
        0
    }
}
