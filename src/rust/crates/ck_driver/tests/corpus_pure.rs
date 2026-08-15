//! The **pure corpus** oracle: every program in `tests/corpus_pure/` is
//! compiled by BOTH compilers — the Rust bootstrap `ckc` and the self-hosted
//! `ckc.ck` (`src/cklang/compiler`, itself compiled and run by the bootstrap
//! in the shared `ck-test` container) — and the two verdicts must equal the
//! program's pinned exit code. Law 5's ratchet: the day the whole oracle is
//! green under `ckc.ck` alone, the Rust dies.
//!
//! Each corpus program is one `Main.ck`-shaped file whose FIRST line pins its
//! exit (`// exit: N`). The bootstrap runs it as an ordinary project; the
//! self-hosted compiler reads it as `input.ck` in its container work dir and
//! emits `a.out`, a freestanding ELF64 this harness then executes directly on
//! the host. Three numbers — pin, bootstrap exit, emitted-program exit — are
//! asserted equal, never approximated.
//!
//! One global lock serializes every container drive (CLAUDE.md §5: the
//! machine is finite — one build/test at a time, never parallel suites).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard};

mod common;
use common::{ck_binary, exit_code};

/// The exact number of programs in `tests/corpus_pure/` — the capability
/// matrix's equality discipline: adding a program fails until its test fn and
/// this number land in the same commit; deleting one is a conscious act.
const PROGRAM_COUNT: usize = 5;

#[test]
fn the_corpus_is_fully_wired() {
    let dir = repo_root().join("tests").join("corpus_pure");
    let found = std::fs::read_dir(&dir)
        .expect("tests/corpus_pure exists")
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().is_some_and(|x| x == "ck"))
        .count();
    assert_eq!(
        found, PROGRAM_COUNT,
        "tests/corpus_pure holds {found} program(s) but PROGRAM_COUNT says \
         {PROGRAM_COUNT} — every program gets its test fn and the count moves \
         in the same commit"
    );
}

#[test]
fn the_oracle_agrees_on_exit_0() {
    oracle("exit_0.ck");
}

#[test]
fn the_oracle_agrees_on_exit_7() {
    oracle("exit_7.ck");
}

#[test]
fn the_oracle_agrees_on_exit_42() {
    oracle("exit_42.ck");
}

#[test]
fn the_oracle_agrees_on_exit_201() {
    oracle("exit_201.ck");
}

#[test]
fn the_oracle_agrees_on_exit_const_42() {
    oracle("exit_const_42.ck");
}

/// Law 1, asserted in bytes: naming the exit code (`const EXIT_CODE: u8`)
/// changes NOTHING about the emitted program — the self-hosted compiler's
/// image for the const program is byte-identical to the literal program's.
/// A const is a compile-time number; it has no size to pay for.
#[test]
fn a_named_exit_code_costs_no_bytes() {
    let _serial = container_lock();
    let literal = selfhost_emit("exit_42.ck");
    let named = selfhost_emit("exit_const_42.ck");
    assert_eq!(
        literal.len(),
        named.len(),
        "naming the exit code changed the image SIZE — a const must be free (Law 1)"
    );
    assert_eq!(
        literal, named,
        "naming the exit code changed the image BYTES — a const must fold to \
         the same immediate its literal is (Law 1)"
    );
}

/// The bytes `ckc.ck` emits for one corpus program — the compile half of
/// [`selfhost_verdict`], without executing the result.
fn selfhost_emit(name: &str) -> Vec<u8> {
    let source_path = repo_root().join("tests").join("corpus_pure").join(name);
    let source = std::fs::read_to_string(&source_path)
        .unwrap_or_else(|e| panic!("read {}: {e}", source_path.display()));
    let work = unique_work("cp-emit");
    let work_dir = work_dir(&work);
    let _teardown = Teardown::new(&work, None);
    std::fs::create_dir_all(&work_dir).expect("create self-host work dir");
    std::fs::write(work_dir.join("input.ck"), source).expect("write input.ck");
    let compiler = repo_root().join("src").join("cklang").join("compiler");
    let status = ck_run(&work, &compiler);
    let driver = exit_code(status, "self-hosted ckc.ck run");
    assert_eq!(driver, 0, "{name}: ckc.ck refused (driver exit {driver})");
    std::fs::read(work_dir.join("a.out")).expect("read the emitted a.out")
}

/// Run one corpus program through both compilers and assert the three-way
/// equality: pin == bootstrap verdict == self-host-emitted verdict.
fn oracle(name: &str) {
    let _serial = container_lock();
    let source_path = repo_root().join("tests").join("corpus_pure").join(name);
    let source = std::fs::read_to_string(&source_path)
        .unwrap_or_else(|e| panic!("read {}: {e}", source_path.display()));
    let pin = pinned_exit(&source, name);

    let bootstrap = bootstrap_verdict(name, &source);
    assert_eq!(
        bootstrap, pin,
        "{name}: the BOOTSTRAP compiler's program exited {bootstrap}, the pin says {pin}"
    );

    let selfhost = selfhost_verdict(name, &source);
    assert_eq!(
        selfhost, pin,
        "{name}: the SELF-HOSTED compiler's program exited {selfhost}, the pin says {pin}"
    );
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
fn selfhost_verdict(name: &str, source: &str) -> i32 {
    let work = unique_work("cp-self");
    let work_dir = work_dir(&work);
    let _teardown = Teardown::new(&work, None);
    std::fs::create_dir_all(&work_dir).expect("create self-host work dir");
    std::fs::write(work_dir.join("input.ck"), source).expect("write input.ck");

    let compiler = repo_root().join("src").join("cklang").join("compiler");
    let status = ck_run(&work, &compiler);
    let driver = exit_code(status, "self-hosted ckc.ck run");
    assert_eq!(
        driver, 0,
        "{name}: ckc.ck refused (driver exit {driver} — its codes: 61 output \
         unwritable, 62 shape, 63 literal range, 64 envelope, 65 input unreadable)"
    );

    let emitted = work_dir.join("a.out");
    let status = Command::new(&emitted)
        .status()
        .unwrap_or_else(|e| panic!("{name}: execute {}: {e}", emitted.display()));
    exit_code(status, "the self-host-emitted ELF")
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
