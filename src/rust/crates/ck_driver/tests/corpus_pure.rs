//! The **pure corpus** oracle: every program in `tests/corpus_pure/` is
//! compiled by BOTH compilers — the Rust bootstrap `ckc` and the self-hosted
//! `ckc.ck` (`src/cklang/compiler`, itself compiled and run by the bootstrap
//! in the shared `ck-test` container) — and the two verdicts must equal the
//! program's pinned exit code. Law 5's ratchet: the day the whole oracle is
//! green under `ckc.ck` alone, the Rust dies.
//!
//! Each corpus program is one `Main.ck`-shaped file whose FIRST line pins its
//! exit (`// exit: N`). Programs are DISCOVERED, never listed: dropping a
//! file into the directory is the whole wiring. Only an exclusion is written
//! by hand — each [`EXCLUDED`] entry carries the one reason it may not run
//! yet, and an entry is an unpaid bill (CLAUDE.md §3a), never a settled
//! state.
//!
//! The bootstrap runs each program as an ordinary project; the self-hosted
//! compiler reads it as `input.ck` in its container work dir and emits
//! `a.out`, a freestanding ELF64 this harness then executes directly on the
//! host. Three numbers — pin, bootstrap exit, emitted-program exit — are
//! asserted equal, never approximated. Programs sharing one pin are
//! spellings of ONE value, so their emitted images must additionally be
//! byte-identical (Laws 1 and 4) — the groups, too, are discovered from the
//! pins.
//!
//! One global lock serializes every container drive (CLAUDE.md §5: the
//! machine is finite — one build/test at a time, never parallel suites).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard};

mod common;
use common::{ck_binary, exit_code};

/// Programs the oracle may NOT drive yet, each with the ONE reason it is
/// excluded. The goal state is the empty list; a stale entry — naming a file
/// that no longer exists — or an entry without a reason fails the run.
const EXCLUDED: [(&str, &str); 0] = [];

/// Every `.ck` program in `tests/corpus_pure/`, sorted, minus [`EXCLUDED`].
fn corpus_programs() -> Vec<String> {
    let dir = repo_root().join("tests").join("corpus_pure");
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .expect("tests/corpus_pure exists")
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| {
            std::path::Path::new(n)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("ck"))
        })
        .collect();
    names.sort();
    assert!(
        !names.is_empty(),
        "tests/corpus_pure holds no programs — the oracle has nothing to prove"
    );
    for (excluded, reason) in EXCLUDED {
        assert!(
            names.iter().any(|n| n.as_str() == excluded),
            "EXCLUDED names `{excluded}`, which is not in tests/corpus_pure — \
             a stale exclusion is debt without a bill"
        );
        assert!(
            !reason.trim().is_empty(),
            "EXCLUDED entry `{excluded}` carries no reason — an unjustified \
             exclusion is an invisible warning"
        );
    }
    names.retain(|n| !EXCLUDED.iter().any(|(e, _)| *e == n.as_str()));
    names
}

/// The oracle over the whole corpus: every discovered program through both
/// compilers, every disagreement reported — never just the first.
#[test]
fn the_oracle_agrees_on_every_corpus_program() {
    let _serial = container_lock();
    let mut failures = Vec::new();
    for name in corpus_programs() {
        if let Err(failure) = oracle(&name) {
            failures.push(failure);
        }
    }
    assert!(
        failures.is_empty(),
        "the oracle disagrees on {} program(s):\n  - {}",
        failures.len(),
        failures.join("\n  - ")
    );
}

/// Law 4, asserted in bytes: EVERY spelling of one value emits the
/// byte-identical image. Programs sharing a pinned exit ARE spellings of one
/// value — a literal, an operator chain, a const (forward or not), a helper
/// fn with a let — so their images may not differ in a single byte, size
/// included: the value exists before the program does (Law 1), and the
/// spelling has no size.
#[test]
fn every_spelling_of_one_value_emits_one_image() {
    let _serial = container_lock();
    let mut groups: BTreeMap<i32, Vec<String>> = BTreeMap::new();
    for name in corpus_programs() {
        let source = corpus_source(&name);
        let pin = pinned_exit(&source, &name);
        groups.entry(pin).or_default().push(name);
    }
    let mut failures = Vec::new();
    for (pin, names) in groups.iter().filter(|(_, names)| names.len() >= 2) {
        match selfhost_emit(&names[0]) {
            Err(failure) => failures.push(failure),
            Ok(reference) => {
                for name in &names[1..] {
                    match selfhost_emit(name) {
                        Err(failure) => failures.push(failure),
                        Ok(image) if image != reference => failures.push(format!(
                            "{name}: image differs from {}'s — every spelling of \
                             {pin} must fold to one image (Laws 1 and 4)",
                            names[0]
                        )),
                        Ok(_) => {}
                    }
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} spelling(s) broke the one-image law:\n  - {}",
        failures.len(),
        failures.join("\n  - ")
    );
}

/// One corpus program's source text.
fn corpus_source(name: &str) -> String {
    let path = repo_root().join("tests").join("corpus_pure").join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

/// The bytes `ckc.ck` emits for one corpus program — the compile half of
/// [`selfhost_verdict`], without executing the result.
fn selfhost_emit(name: &str) -> Result<Vec<u8>, String> {
    let source = corpus_source(name);
    let work = unique_work("cp-emit");
    let work_dir = work_dir(&work);
    let _teardown = Teardown::new(&work, None);
    std::fs::create_dir_all(&work_dir).expect("create self-host work dir");
    std::fs::write(work_dir.join("input.ck"), source).expect("write input.ck");
    let compiler = repo_root().join("src").join("cklang").join("compiler");
    let status = ck_run(&work, &compiler);
    let driver = exit_code(status, "self-hosted ckc.ck run");
    if driver != 0 {
        return Err(format!("{name}: ckc.ck refused (driver exit {driver})"));
    }
    Ok(std::fs::read(work_dir.join("a.out")).expect("read the emitted a.out"))
}

/// Run one corpus program through both compilers: pin == bootstrap verdict ==
/// self-host-emitted verdict, or the one sentence naming the disagreement.
fn oracle(name: &str) -> Result<(), String> {
    let source = corpus_source(name);
    let pin = pinned_exit(&source, name);

    let bootstrap = bootstrap_verdict(name, &source);
    if bootstrap != pin {
        return Err(format!(
            "{name}: the BOOTSTRAP compiler's program exited {bootstrap}, the pin says {pin}"
        ));
    }

    let selfhost = selfhost_verdict(name, &source)?;
    if selfhost != pin {
        return Err(format!(
            "{name}: the SELF-HOSTED compiler's program exited {selfhost}, the pin says {pin}"
        ));
    }
    Ok(())
}

/// The `// exit: N` pin on the program's first line — strict, no fallback.
fn pinned_exit(source: &str, name: &str) -> i32 {
    let first = source.lines().next().unwrap_or_default();
    let n = first
        .strip_prefix("// exit: ")
        .unwrap_or_else(|| panic!("{name}: first line must be `// exit: N`, got `{first}`"));
    n.trim()
        .parse()
        .unwrap_or_else(|e| panic!("{name}: unparseable exit pin `{n}`: {e}"))
}

/// Compile and run `source` with the Rust bootstrap as an ordinary project;
/// the container run's exit code IS the program's.
fn bootstrap_verdict(name: &str, source: &str) -> i32 {
    let dir = temp_project(name, source);
    let work = unique_work("cp-boot");
    let _teardown = Teardown::new(&work, Some(dir.clone()));
    let status = ck_run(&work, &dir);
    exit_code(status, "bootstrap ckc run")
}

/// Compile `source` with the self-hosted `ckc.ck` (run by the bootstrap in
/// the container, reading `input.ck` from its work dir), then execute the
/// emitted `a.out` directly on the host.
fn selfhost_verdict(name: &str, source: &str) -> Result<i32, String> {
    let work = unique_work("cp-self");
    let work_dir = work_dir(&work);
    let _teardown = Teardown::new(&work, None);
    std::fs::create_dir_all(&work_dir).expect("create self-host work dir");
    std::fs::write(work_dir.join("input.ck"), source).expect("write input.ck");

    let compiler = repo_root().join("src").join("cklang").join("compiler");
    let status = ck_run(&work, &compiler);
    let driver = exit_code(status, "self-hosted ckc.ck run");
    if driver != 0 {
        return Err(format!(
            "{name}: ckc.ck refused (driver exit {driver} — its codes: 61 output \
             unwritable, 62 shape, 63 value range, 64 envelope, 65 input \
             unreadable, 66..=77 the value laws in Recognize's err order: u8 \
             width, zero divisor, overflow, const cycle, const envelope, paren \
             envelope, duplicate name, call depth, arity, fn/param/let envelopes)"
        ));
    }

    let emitted = work_dir.join("a.out");
    let status = Command::new(&emitted)
        .status()
        .unwrap_or_else(|e| panic!("{name}: execute {}: {e}", emitted.display()));
    Ok(exit_code(status, "the self-host-emitted ELF"))
}

/// `ckc --container ck-test --work <work> run <dir> --stdlib <corpus stdlib>`.
fn ck_run(work: &str, dir: &Path) -> std::process::ExitStatus {
    let stdlib = repo_root().join("tests").join("corpus").join("stdlib");
    Command::new(ck_binary())
        .args([
            "--container",
            ck_driver::container::TEST_CONTAINER,
            "--work",
            work,
        ])
        .arg("run")
        .arg(dir)
        .arg("--stdlib")
        .arg(&stdlib)
        .status()
        .expect("spawn the `ckc` binary")
}

/// A fresh per-call temp project directory holding `project.ck` + `Main.ck`.
fn temp_project(name: &str, source: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "ck-corpus-pure-{}-{name}-{}",
        std::process::id(),
        next_seq()
    ));
    std::fs::create_dir_all(&dir).expect("create project temp dir");
    std::fs::write(
        dir.join("project.ck"),
        "mod Project\n\nconst name: String = \"corpus_pure\"\nconst deps: List<String> = []\n",
    )
    .expect("write project.ck");
    std::fs::write(dir.join("Main.ck"), source).expect("write Main.ck");
    dir
}

/// The per-run bind-mount host subdir — `ck_driver::run::work_dir_for`'s law,
/// restated locally because that fn is not in the crate's public test surface.
fn work_dir(work: &str) -> PathBuf {
    std::env::temp_dir().join("ck-work").join(work)
}

fn unique_work(prefix: &str) -> String {
    format!("{prefix}-{}-{}", std::process::id(), next_seq())
}

fn next_seq() -> u32 {
    static SEQ: AtomicU32 = AtomicU32::new(0);
    SEQ.fetch_add(1, Ordering::Relaxed)
}

/// The one-at-a-time container lock (§5). A poisoned lock (a failed sibling
/// test) still serializes — the guard itself is what matters.
fn container_lock() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The repo root, four parents above this crate's manifest dir
/// (`<repo>/src/rust/crates/ck_driver`).
fn repo_root() -> PathBuf {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut ancestors = manifest.ancestors();
    for _ in 0..4 {
        let _ = ancestors.next();
    }
    ancestors
        .next()
        .expect("repo root reachable from CARGO_MANIFEST_DIR")
        .to_path_buf()
}

/// Removes this test's work subdir (and temp project, if any) on drop — pass
/// or fail, the machine is left clean.
struct Teardown {
    work: String,
    project: Option<PathBuf>,
}

impl Teardown {
    fn new(work: &str, project: Option<PathBuf>) -> Self {
        Self {
            work: work.to_owned(),
            project,
        }
    }
}

impl Drop for Teardown {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(work_dir(&self.work));
        if let Some(dir) = &self.project {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}
