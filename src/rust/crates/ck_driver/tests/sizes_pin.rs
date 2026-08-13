//! **The sizes pin** — `plan_sizes.md` §3, Stage 0.
//!
//! `plan_sizes` moves the whole size law out of Rust and into `.ck` source, in
//! five stages, and Stage 3 rewrites the numbers every corpus binary is built
//! from. A wrong byte there is loud; a wrong *query* number is quiet forever.
//! So before any of it starts, this gate freezes what the compiler computes
//! today: for every directory under `tests/corpus/`, the `ckc sizes` tree, the
//! `ckc run --mem` arena report, and both exit codes, committed under
//! `tests/sizes_pin/` and compared **byte for byte** on every run.
//!
//! From here on, a line that moves in `tests/sizes_pin/*.pin` is a size the
//! compiler computes differently than it did — which is exactly the event the
//! later stages must be reviewed against. Nothing is asserted about whether the
//! numbers are *right*; the pin records what they *are*.
//!
//! # Membership is structural — there is no app list
//!
//! Every directory under `tests/corpus/` is pinned, `stdlib` and `types`
//! included. Neither is a runnable app today and both pin as refused, which is
//! itself a fact worth freezing (a stdlib that starts compiling shows up here).
//! An exemption list would be the "silent cap" `corpus.rs` and `corpus_run.rs`
//! both refuse: nothing can be left out, because nothing is enumerated by hand.
//! The pin file set is asserted equal to the app set in both directions.
//!
//! # What a `.pin` holds, and what it deliberately does not
//!
//! In scope — the three things Stage 0 names, and only those:
//!
//! 1. `ckc sizes` **stdout** and its exit code. Stdout is the tree and nothing
//!    else (diagnostics go to stderr, asserted by `sizes_query.rs`), so a
//!    refused app pins as an empty tree rather than as a wall of prose.
//! 2. The `ckc run --mem` **arena report** — the `arena (calculated)` /
//!    `arena (measured high-water)` / `gate:` block, or the `ckc: --mem:` line
//!    when the entry actor cannot be sized.
//! 3. The **run exit code**.
//!
//! Out of scope, each for a stated reason:
//!
//! - **Rendered diagnostics.** Eleven corpus directories are refused by today's
//!   front end. Their diagnostics are already reconciled — exhaustively, by
//!   code and position — against each app's `trap.md` by `corpus.rs`. Re-pinning
//!   the rendered prose here would be a second store of the same fact, and one
//!   that moves every time a message is reworded. The matrix rule ("variants,
//!   never prose") applies to a snapshot for the same reason.
//! - **The run narration** (`compiled in …`, `reusing container …`,
//!   `app execution …`, `container round-trip …`). Wall-clock, and the
//!   app-execution line changes *variant* with load (`AppTiming::BelowNoise`
//!   fires under a millisecond), so it is not stable even in shape.
//! - **`binary size: N bytes`.** Deterministic, but it is the link phase's
//!   number, not a `--mem` number, and it moves on any codegen change. Emit
//!   determinism has its own gate (`reproducible_emit.rs`). Keeping it out is
//!   what makes a diff in this pin mean "a SIZE moved" and nothing else.
//! - **The program's own stdout.** Not a size — and it is genuinely
//!   nondeterministic for the eight `primes_actor_garage*` apps, which are
//!   wall-clock drag-race benchmarks: each runs for five seconds and prints the
//!   pass count it reached (`cklang;2848;5.001567904;…` vs `…;2846;…` on two
//!   consecutive runs). Their **exit codes** are stable and are pinned; their
//!   output is not pinnable by construction, and pretending otherwise would be
//!   the fudge. Everything else observed here reproduced byte-identically over
//!   two consecutive sweeps.
//!
//! # Re-pinning
//!
//! ```sh
//! CK_SIZES_PIN_BLESS=1 cargo test -p ck_driver --test sizes_pin
//! ```
//!
//! then read the diff. A moved line is a moved number; commit it with the
//! change that moved it, never on its own.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

mod common;

use common::{ck_binary, exit_code};

/// Set to rewrite every `.pin` from what the compiler does now. Never set in a
/// gate run: blessing is the deliberate act of accepting a moved number.
const BLESS: &str = "CK_SIZES_PIN_BLESS";

/// The `--mem` arena report's first line, and the anchor the report is sliced
/// from. `format_arena_report` writes it verbatim and everything after it
/// belongs to the report.
const ARENA_ANCHOR: &str = "arena (calculated):";

/// The line `--mem` prints instead of a report when the entry actor cannot be
/// sized at all (an app with a bare `fn main` declares no actor).
const MEM_REFUSAL_ANCHOR: &str = "ckc: --mem:";

/// What a pin says when the stage produced nothing to record.
const EMPTY_TREE: &str = "(no tree — stdout was empty)";
const NO_REPORT: &str = "(no arena report — the run never reached one)";

#[test]
fn every_corpus_app_matches_its_committed_sizes_pin() {
    let root = repo_root();
    let apps = corpus_apps(&root);
    assert!(
        !apps.is_empty(),
        "tests/corpus/ holds no directories — the pin would pass vacuously"
    );

    let pin_dir = root.join("tests").join("sizes_pin");
    let bless = std::env::var_os(BLESS).is_some();
    let ckc = ck_binary();

    let mut failures = Vec::new();
    for app in &apps {
        let observed = observe(&ckc, &root, app);
        let path = pin_dir.join(format!("{app}.pin"));
        if bless {
            std::fs::write(&path, &observed)
                .unwrap_or_else(|e| panic!("write {}: {e}", path.display()));
            continue;
        }
        match std::fs::read_to_string(&path) {
            Ok(pinned) if pinned == observed => {}
            Ok(pinned) => failures.push(drift_report(app, &pinned, &observed)),
            Err(e) => failures.push(format!(
                "`{app}`: no pin at tests/sizes_pin/{app}.pin ({e}).\n  \
                 Every directory under tests/corpus/ carries one — membership is \
                 structural, so a new corpus app is pinned the moment it lands. \
                 Run `{BLESS}=1 cargo test -p ck_driver --test sizes_pin` and \
                 commit the new file with the app."
            )),
        }
    }

    if !bless {
        failures.extend(orphan_pins(&pin_dir, &apps));
    }

    assert!(
        failures.is_empty(),
        "{} of {} corpus director(ies) drifted from the sizes pin:\n\n{}\n\n\
         The pin is plan_sizes Stage 0: it freezes what the compiler computes \
         TODAY so that every later stage has a byte-identical acceptance \
         baseline. A drift here is a number that moved. Read it, decide whether \
         the move is the one your change intended, and only then re-pin with\n  \
         {BLESS}=1 cargo test -p ck_driver --test sizes_pin\n\
         committing the moved pin in the SAME commit as the change that moved it.",
        failures.len(),
        apps.len(),
        failures.join("\n\n"),
    );
}

/// Run both queries over one corpus directory and render its pin text.
fn observe(ckc: &Path, root: &Path, app: &str) -> String {
    let (sizes_exit, tree) = run_sizes(ckc, root, app);
    let (run_exit, report) = run_mem(ckc, root, app);
    render(app, sizes_exit, &tree, run_exit, &report)
}

/// `ckc sizes tests/corpus/<app> --stdlib tests/corpus/stdlib`, from the repo
/// root so the tree's file paths are repo-relative and this machine's checkout
/// location never reaches a committed snapshot.
fn run_sizes(ckc: &Path, root: &Path, app: &str) -> (i32, String) {
    let out = Command::new(ckc)
        .current_dir(root)
        .arg("sizes")
        .arg(format!("tests/corpus/{app}"))
        .arg("--stdlib")
        .arg("tests/corpus/stdlib")
        .output()
        .expect("spawn the `ckc` binary");
    (
        exit_code(out.status, &format!("ckc sizes tests/corpus/{app}")),
        String::from_utf8_lossy(&out.stdout).into_owned(),
    )
}

/// `ckc --container ck-test --work <key> run tests/corpus/<app> --stdlib … --mem`,
/// returning the exit code and the arena report sliced out of stderr.
fn run_mem(ckc: &Path, root: &Path, app: &str) -> (i32, String) {
    let work = format!("ck-sizespin-{}-{app}", std::process::id());
    let _guard = Teardown(work.clone());
    let out = Command::new(ckc)
        .current_dir(root)
        .args([
            "--container",
            ck_driver::container::TEST_CONTAINER,
            "--work",
        ])
        .arg(&work)
        .arg("run")
        .arg(format!("tests/corpus/{app}"))
        .arg("--stdlib")
        .arg("tests/corpus/stdlib")
        .arg("--mem")
        .output()
        .expect("spawn the `ckc` binary");
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    (
        exit_code(out.status, &format!("ckc run tests/corpus/{app} --mem")),
        arena_report(&stderr, root),
    )
}

/// Slice the `--mem` arena report out of the run's stderr.
///
/// The report is the tail of the stream — `arena_report` prints it last, after
/// the narration — so the first anchor line and everything below it *is* the
/// report. When the entry actor cannot be sized at all, `--mem` prints one
/// `ckc: --mem:` line instead, which is that outcome's whole record.
///
/// The refusal line names the app by its canonical absolute path, so the repo
/// root is folded to `<repo>` — the one substitution this harness makes, and it
/// exists so a snapshot does not encode where somebody checked the repo out.
fn arena_report(stderr: &str, root: &Path) -> String {
    let root = root.to_string_lossy().into_owned();
    if let Some(at) = stderr.find(ARENA_ANCHOR) {
        return stderr[at..].replace(&root, "<repo>");
    }
    stderr
        .lines()
        .find(|l| l.starts_with(MEM_REFUSAL_ANCHOR))
        .map(|l| l.replace(&root, "<repo>"))
        .unwrap_or_default()
}

/// The committed text for one directory. Every block is trimmed and re-joined
/// with exactly one newline, so trailing-whitespace churn can never show up as
/// a moved number.
fn render(app: &str, sizes_exit: i32, tree: &str, run_exit: i32, report: &str) -> String {
    let tree = block(tree, EMPTY_TREE);
    let report = block(report, NO_REPORT);
    format!(
        "# sizes pin — {app}\n\
         #\n\
         # GENERATED by `src/rust/crates/ck_driver/tests/sizes_pin.rs` — do not hand-edit.\n\
         # Re-pin:  {BLESS}=1 cargo test -p ck_driver --test sizes_pin\n\
         # Then read the diff: a moved line is a size the compiler now computes\n\
         # differently. Scope and reasoning: tests/sizes_pin/README.md.\n\
         \n\
         ## `ckc sizes` — exit {sizes_exit}\n\
         \n\
         {tree}\n\
         \n\
         ## `ckc run --mem` — exit {run_exit}\n\
         \n\
         {report}\n"
    )
}

/// A captured stream as a pin block: its trimmed text, or `empty` when it holds
/// nothing.
fn block(text: &str, empty: &str) -> String {
    let trimmed = text.trim_end();
    if trimmed.is_empty() {
        empty.to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// The first differing line of a drifted pin, with both sides — enough to see
/// what moved without printing two whole trees.
fn drift_report(app: &str, pinned: &str, observed: &str) -> String {
    let first = pinned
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
        );
    format!("`{app}`: tests/sizes_pin/{app}.pin no longer matches the compiler.\n{first}")
}

/// Pin files with no corpus directory behind them. A pin is only legitimately
/// removed when its app is, so an orphan is a stale snapshot, not a skip.
fn orphan_pins(pin_dir: &Path, apps: &[String]) -> Vec<String> {
    let expected: BTreeSet<&str> = apps.iter().map(String::as_str).collect();
    let mut stale = Vec::new();
    let entries = std::fs::read_dir(pin_dir)
        .unwrap_or_else(|e| panic!("read {}: {e}", pin_dir.display()))
        .filter_map(Result::ok);
    for entry in entries {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("pin") {
            continue;
        }
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_owned();
        if !expected.contains(stem.as_str()) {
            stale.push(format!(
                "`{stem}`: tests/sizes_pin/{stem}.pin pins a directory that is not \
                 under tests/corpus/ any more. Delete the pin in the same commit \
                 as the app it belonged to."
            ));
        }
    }
    stale
}

/// Every directory under `tests/corpus/`, sorted. Directory iteration IS the
/// membership rule — see the module docs.
fn corpus_apps(root: &Path) -> Vec<String> {
    let dir = root.join("tests").join("corpus");
    let mut apps: Vec<String> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("read {}: {e}", dir.display()))
        .filter_map(Result::ok)
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    apps.sort();
    apps
}

/// Removes one app's work subdir on drop; the shared container persists.
struct Teardown(String);

impl Drop for Teardown {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(ck_driver::run::work_dir_for(&self.0));
    }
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
