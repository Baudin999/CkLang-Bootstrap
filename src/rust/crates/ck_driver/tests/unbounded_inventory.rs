//! **The unbounded inventory** — `plan_determinism.md` §3, Stage U0.
//!
//! DET-2 is the law enforced at one door and waved through at the other: a
//! footprint the compiler cannot bound is *reported* (`N B + unbounded`) and the
//! binary links anyway. Stage U1 turns that report into an `E07xx` refusal.
//! Before a refusal can be switched on, its blast radius has to be known and
//! frozen — that is this gate.
//!
//! It pins **every component the size analysis cannot bound today**, across
//! both corpus roots ([`ck_cktest::CORPUS_ROOTS`] — `tests/corpus/` and
//! `tests/corpus_test_run/`), as `(app, fn, component)` rows in
//! `tests/sizes_pin/unbounded_inventory.txt`, compared byte for byte.
//!
//! # Why this exists next to `sizes_pin.rs` rather than inside it
//!
//! The sizes pin freezes what the compiler *computes* for the 36 directories
//! under `tests/corpus/`. It is scoped to that root by `plan_sizes` Stage 0, and
//! it says so. But the U0 sweep found the unbounded sites are **not** where the
//! position of record put them: `ml_tictactoe` is the only carrier *among
//! pinned apps*, and 31 further carriers live in `tests/corpus_test_run/`, which
//! no size gate covered at all. Those 31 could drift — gain sites, lose sites,
//! change reason — with nothing failing. Widening the sizes pin to 146
//! directories would drag the whole `ckc run --mem` container sweep with it for
//! a fact that is front-end only; this gate takes the narrow slice instead: no
//! containers, no byte counts, just *what could not be bounded, and why*.
//!
//! # The rule: the inventory may only SHRINK — with ONE named exception
//!
//! Same shape as the condemned-allocation freeze in `architecture/alloc.rs`, and
//! for the same reason. Every row is condemned — U1 refuses it — so:
//!
//! - a **new** row fails: a corpus app just gained a footprint the compiler
//!   cannot prove, and U1's refusal would have to grow to meet it;
//! - a **removed** row fails too, telling the author to re-pin in the same
//!   commit, so progress is recorded rather than silently absorbed.
//!
//! There is no allow-list. The table **is** the list, and it is closed by
//! construction: membership is directory iteration over both roots, never a
//! hand-kept set of names.
//!
//! **The exception — a retraction.** The ledger counts what the analysis
//! *cannot prove*, not what the program *cannot bound*, and those differ
//! whenever the analysis is not yet looking everywhere. When a blind spot in
//! the analysis is fixed, rows appear that were always true and merely unseen,
//! and the count goes UP while the compiler gets more honest, not less. That is
//! a **false proof being retracted**, and it is the one legitimate growth.
//!
//! It has happened once, and the number is the record: ruling #35 (a1) made the
//! size call graph span the whole closure instead of stopping at each module
//! file, and the inventory went **50 → 263 components** across the same 12 apps.
//! Nothing regressed; `ml_othello`'s `main` (app deleted 2026-08-17; the
//! measurement below is the historical record, not a live row) had been
//! reporting `11152 B fully
//! bounded` while calling `Othello::apply_move`, a carrier of 29 rows it could
//! not see. Growth for any other reason is a regression and reads as one.
//!
//! # What a row is
//!
//! A node the size query tagged [`kind::UNBOUNDED`] — the classification is
//! `ck_types::arena_size`'s, read structurally off the query tree, never
//! matched out of rendered prose — attributed to its app and to its enclosing
//! `fn` / `test fn`. The label is the query's own `"{path}: {ty} — {reason}"`,
//! so a row carries the call-graph position, the type, and the reason in the
//! analysis's words.
//!
//! 42 rows sit under **no** `fn`: they are `record` fields, reported against
//! the declaration rather than an activation (`Address.Street: String`). Those
//! read `<no enclosing fn>`, which is the honest owner — the component's own
//! path already names the field, and inventing a fn for it would be worse than
//! saying there is none.
//!
//! An app whose closure does not resolve contributes **nothing**: it has no
//! tree, so it cannot carry a component. That is not an exemption — a refused
//! app is already frozen by `corpus.rs` (diagnostics) and, for the
//! `tests/corpus/` half, by `sizes_pin.rs` (an empty tree and its exit code).
//!
//! # What the inventory has already bought (U0 → U1-pre)
//!
//! U0 froze **396 components across 32 apps**, and 375 of them — 95% — were
//! `bare String content`: `ck_types::arena_size`'s `walk_nominal` pushed
//! `StringContent` for any `is_string` nominal without ever reading the written
//! bound, the debt `tests/corpus_test_run/records_01/Main.ck` calls "owned debt
//! #3". U1-pre made the fold read it (`written_bound`, the same reader
//! `List<T, N>` uses), and **that entire family retired at once: 375 → 0**,
//! taking the inventory to **21 components across 11 apps**.
//!
//! That is what this file is for. The 375 were invisible before U0 pinned them
//! — 31 of the 32 carrier apps live in `tests/corpus_test_run/`, which no size
//! gate covered — and once pinned, a single fold change retired them in one
//! measured step instead of an app-by-app rewrite.
//!
//! The residue is the three compiler-side families, all of which an app author
//! cannot spell away: 12 `un-instantiated generic parameter` rows (a generic
//! `fn`'s declaration is priced, never its instantiations), 8 `unresolved type`
//! rows (`Ty::Unknown` reaching a frame, in the DI/mock apps), and 1
//! `LowerError::ListLayout` body that does not lower. They are U1's target.
//!
//! # Re-pinning
//!
//! ```sh
//! CK_UNBOUNDED_PIN_BLESS=1 cargo test -p ck_driver --test unbounded_inventory
//! ```
//!
//! then read the diff, and commit it with the change that moved it.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use ck_driver::compile::app_sizes;
use ck_driver::query::{Node, kind};

/// Set to rewrite the inventory from what the compiler does now. Never set in a
/// gate run: blessing is the deliberate act of accepting a moved row.
const BLESS: &str = "CK_UNBOUNDED_PIN_BLESS";

/// The committed inventory, relative to the repo root.
const PIN: &str = "tests/sizes_pin/unbounded_inventory.txt";

#[test]
fn every_unbounded_component_in_the_corpus_is_pinned() {
    let root = repo_root();
    let observed = observe(&root);
    let path = root.join(PIN);

    if std::env::var_os(BLESS).is_some() {
        std::fs::write(&path, &observed)
            .unwrap_or_else(|e| panic!("write {}: {e}", path.display()));
        return;
    }

    let pinned = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("read {} ({e}) — re-pin with {BLESS}=1", path.display()));

    assert!(
        pinned == observed,
        "the unbounded inventory moved.\n{}\n\n\
         Every row is a footprint the compiler cannot prove, and \
         plan_determinism.md Stage U1 turns each into an E07xx refusal — so the \
         inventory may only SHRINK. A NEW row means an app gained an unprovable \
         footprint; a REMOVED row means one was discharged and the pin owes an \
         update in the same commit. The ONE legitimate growth is a retraction — \
         the analysis stopped being blind somewhere and rows that were always \
         true became visible; say so explicitly in the commit if that is what \
         this is. Re-pin with\n  \
         {BLESS}=1 cargo test -p ck_driver --test unbounded_inventory",
        first_difference(&pinned, &observed),
    );
}

/// Render the inventory from a fresh sweep of both corpus roots.
fn observe(root: &Path) -> String {
    let stdlib = root.join("tests").join("corpus").join("stdlib");

    let mut rows: Vec<(String, String, String)> = Vec::new();
    for (app, dir) in corpus_apps(root) {
        // A closure that does not resolve has no tree, so it carries no
        // component. Structural, not an exemption — see the module docs.
        let Ok(tree) = app_sizes(&dir, &stdlib) else {
            continue;
        };
        let mut found = Vec::new();
        collect(&tree, None, &mut found);
        for (owner, label) in found {
            rows.push((app.clone(), owner, label));
        }
    }
    rows.sort();

    let mut by_reason: BTreeMap<&str, usize> = BTreeMap::new();
    for (_, _, label) in &rows {
        // The query writes `"{path}: {ty} — {reason}"`; the reason is the tail.
        let reason = label.rsplit_once(" — ").map_or(label.as_str(), |(_, r)| r);
        *by_reason.entry(reason).or_default() += 1;
    }
    let apps: std::collections::BTreeSet<&str> = rows.iter().map(|(a, _, _)| a.as_str()).collect();

    let mut out = String::new();
    out.push_str(
        "# The unbounded inventory — plan_determinism.md §3, Stage U0\n\
         #\n\
         # GENERATED by src/rust/crates/ck_driver/tests/unbounded_inventory.rs — do not hand-edit.\n\
         # Re-pin:  CK_UNBOUNDED_PIN_BLESS=1 cargo test -p ck_driver --test unbounded_inventory\n\
         #\n\
         # Every component the size analysis cannot bound today, over both corpus\n\
         # roots. Each row is condemned: Stage U1 turns it into an E07xx refusal.\n\
         # The inventory may only SHRINK — scope and reasoning are in the gate's\n\
         # module docs.\n\
         #\n",
    );
    let _ = writeln!(
        out,
        "# TOTALS  apps: {}  components: {}\n#\n# BY REASON",
        apps.len(),
        rows.len()
    );
    for (reason, n) in &by_reason {
        let _ = writeln!(out, "#   {n:>4}  {reason}");
    }
    out.push('\n');

    let mut current = "";
    for (app, owner, label) in &rows {
        if app != current {
            if !current.is_empty() {
                out.push('\n');
            }
            let _ = writeln!(out, "{app}");
            current = app;
        }
        let _ = writeln!(out, "  {owner}  {label}");
    }
    out
}

/// Every unbounded component under `node`, paired with the `fn` that owns it.
fn collect(node: &Node, owner: Option<&str>, out: &mut Vec<(String, String)>) {
    let owner = if node.kind == Some(kind::FN) || node.kind == Some(kind::TEST) {
        Some(node.label.as_str())
    } else {
        owner
    };
    if node.kind == Some(kind::UNBOUNDED) {
        out.push((
            owner.unwrap_or("<no enclosing fn>").to_owned(),
            node.label.clone(),
        ));
    }
    for child in &node.children {
        collect(child, owner, out);
    }
}

/// Every directory under every corpus root, as `("<root>/<app>", path)`, sorted.
/// Directory iteration IS the membership rule — there is no app list.
fn corpus_apps(root: &Path) -> Vec<(String, PathBuf)> {
    let mut apps = Vec::new();
    for corpus in ck_cktest::CORPUS_ROOTS {
        let dir = root.join("tests").join(corpus);
        let entries = std::fs::read_dir(&dir)
            .unwrap_or_else(|e| panic!("read {}: {e}", dir.display()))
            .filter_map(Result::ok);
        for entry in entries {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            apps.push((format!("{corpus}/{name}"), path));
        }
    }
    apps.sort();
    apps
}

/// The first differing line of a moved inventory, with both sides.
fn first_difference(pinned: &str, observed: &str) -> String {
    pinned
        .lines()
        .zip(observed.lines())
        .enumerate()
        .find(|(_, (a, b))| a != b)
        .map_or_else(
            || {
                format!(
                    "  no line differs, but the length does: pinned {} line(s), observed {}",
                    pinned.lines().count(),
                    observed.lines().count()
                )
            },
            |(i, (a, b))| {
                format!(
                    "  first difference at line {}:\n    pinned:   {a}\n    observed: {b}",
                    i + 1
                )
            },
        )
}

/// The repo root, four parents above this crate's manifest dir
/// (`<repo>/src/rust/crates/ck_driver`).
fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(4)
        .expect("repo root reachable from CARGO_MANIFEST_DIR")
        .to_path_buf()
}
