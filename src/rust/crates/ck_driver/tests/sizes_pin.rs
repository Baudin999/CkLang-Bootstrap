//! **The sizes pin** — `plan_sizes.md` §3, Stage 0.
//!
//! `plan_sizes` moves the whole size law out of Rust and into `.ck` source, in
//! five stages, and Stage 3 rewrites the numbers every corpus binary is built
//! from. A wrong byte there is loud; a wrong *query* number is quiet forever.
//! So before any of it starts, this gate freezes what the compiler computes
//! today: for every directory under `tests/corpus/`, the `ckc sizes` tree and
//! its exit code, committed under `tests/sizes_pin/` and compared **byte for
//! byte** on every run.
//!
//! # This gate does not RUN anything (owner ruling, 2026-08-18)
//!
//! It used to also pin a `ckc run --mem` arena report and run exit code for
//! every corpus directory. That was a straight violation of the split
//! `corpus_run.rs` states in its own header — "`tests/corpus/` … apps that
//! exist to be **read** … Compile-checked by `corpus.rs`; never run" — and this
//! gate was the only thing in the suite executing that tree.
//!
//! The cost was not incidental. Eight of those directories are the
//! `primes_actor_garage*` **drag-race benchmarks**, which run for five seconds
//! each by design. Serially that was ~40 s of a ~51 s gate: the single largest
//! item in the whole suite, spent measuring throughput nothing asserts on, on a
//! machine with a degraded core (`cpu_broken.md`). A benchmark is not a test,
//! and the suite is not where you run one.
//!
//! **What was subtracted, precisely.** The `--mem` half pinned three things:
//! `arena (calculated)` (a compile-time number, and `ckc sizes` — still pinned
//! here — is the query that reports it), `arena (measured high-water)`, and the
//! run exit code. The measured high-water read **`0 B` in all nine apps that
//! produced a report at all**, so the observation the run existed to make was a
//! constant, re-derived 37 times per gate run at five seconds a head for eight
//! of them. The `--mem` mechanism itself — the calculated-vs-measured gate, and
//! its refusal line for an app that declares no actor — is exercised where
//! running is sanctioned, against apps that must work.
//!
//! Sizes are a **compile-time** law. Pinning them never needed a container.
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
//! - **Anything that requires the app to RUN** — its stdout, its exit code, its
//!   measured arena high-water. See the ruling above: this gate observes the
//!   compiler, not the program. (The eight `primes_actor_garage*` apps are why
//!   that line matters most: they are wall-clock drag races whose stdout —
//!   `cklang;2848;5.001567904;…` vs `…;2846;…` on two consecutive runs — was
//!   never pinnable by construction.) Everything this gate does observe
//!   reproduced byte-identically over repeated sweeps.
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

/// What a pin says when the stage produced nothing to record.
const EMPTY_TREE: &str = "(no tree — stdout was empty)";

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

    // Swept across a bounded pool rather than one app at a time. Nothing pinned
    // here is load-dependent, which is what makes that safe: every `.pin` records
    // the `ckc sizes` tree (a compile-time computation), the arena report — whose
    // measured high-water is `0 B` in all nine apps that produce one — and the
    // exit code, which is `0` for all eight `primes_actor_garage*` drag races
    // however many passes their five seconds reached. The one genuinely
    // load-dependent observation, those apps' stdout, was already out of the pin
    // by construction (see the module note above), so concurrency cannot reach
    // anything this gate compares.
    let mut failures = common::sweep(&apps, |app| {
        let observed = observe(&ckc, &root, app);
        let path = pin_dir.join(format!("{app}.pin"));
        if bless {
            std::fs::write(&path, &observed)
                .unwrap_or_else(|e| panic!("write {}: {e}", path.display()));
            return None;
        }
        match std::fs::read_to_string(&path) {
            Ok(pinned) if pinned == observed => None,
            Ok(pinned) => Some(drift_report(app, &pinned, &observed)),
            Err(e) => Some(format!(
                "`{app}`: no pin at tests/sizes_pin/{app}.pin ({e}).\n  \
                 Every directory under tests/corpus/ carries one — membership is \
                 structural, so a new corpus app is pinned the moment it lands. \
                 Run `{BLESS}=1 cargo test -p ck_driver --test sizes_pin` and \
                 commit the new file with the app."
            )),
        }
    });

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

/// Run the sizes query over one corpus directory and render its pin text.
fn observe(ckc: &Path, root: &Path, app: &str) -> String {
    let (sizes_exit, tree) = run_sizes(ckc, root, app);
    render(app, sizes_exit, &tree)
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

/// The committed text for one directory. Every block is trimmed and re-joined
/// with exactly one newline, so trailing-whitespace churn can never show up as
/// a moved number.
fn render(app: &str, sizes_exit: i32, tree: &str) -> String {
    let tree = block(tree, EMPTY_TREE);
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
         {tree}\n"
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

/// The repo root, four parents above this crate's manifest dir
/// (`<repo>/src/rust/crates/ck_driver`).
fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(4)
        .expect("repo root reachable from CARGO_MANIFEST_DIR")
        .to_path_buf()
}
