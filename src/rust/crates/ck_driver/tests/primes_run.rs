//! The **primes gate** — the first COMPUTATIONAL-SCALE stone (the Primes
//! drag-race seed): the sieve of Eratosthenes to 1,000,000 in pure CkLang
//! over the Memory floor — ~3.1M `while<N>` iterations (2,122,048 strikes +
//! the 999,999-step count walk) over a 1,000,001-byte flag region, a scale
//! no other stone reaches, designed entirely inside the landed language (no
//! integer `/` or `%`, no bit ops — one `::<u8>` byte per flag, strikes
//! advance by `j + f`; no allocation inside any loop — one up-front scratch
//! region holds every memory-held cursor).
//!
//! The stone (`corpus/primes`) carries the proof as an exact-value chain
//! (the `mailbox_ring` pattern): `count == 78498` (pi(10^6), load-bearing),
//! 999,983 (the largest prime under the limit) UNMARKED, 999,981
//! (= 3 * 333,327) MARKED, 2 unmarked, 4 marked — five distinct failure
//! exits (1..5), all held -> **exit 42**. This gate asserts that exit, the
//! freestanding sibling-gate properties (empty `NEEDED`, empty `nm -u`, no
//! libc/`ck_rt` symbols, low KB), and REPORTS the timed container re-exec
//! of the linked binary (the `clock_coalesce_run.rs` measurement pattern —
//! compile time kept out by re-exec'ing): the whole sieve is pure CPU over
//! one mmap'd megabyte, so the round-trip is dominated by `docker exec`
//! overhead — a run measured in SECONDS would be pathological.
//!
//! Docker + host binutils are hard requirements, so this is not `#[ignore]`d;
//! a process-unique work name plus a `Drop` guard keep it parallel-safe.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Instant;

/// The stone's success exit — reachable only when every check in the sieve
/// proof chain held (`Main.ck`'s nested exact-value `match`).
const PROOF_EXIT: i32 = 42;

/// A byte-flag sieve of Eratosthenes to 1,000,000 through the CkLang Memory
/// floor: the known prime count plus four marked/unmarked spot checks —
/// exit 42, freestanding, and the ~3.1M-iteration run's container
/// round-trip reported (milliseconds expected).
#[test]
fn fn_main_sieves_a_million_and_lands_the_known_prime_count() {
    let app_name = "primes";
    let name = unique_name(&format!("ck-{app_name}"));
    let guard = Teardown::new(&name);
    let app = corpus_app(app_name);

    // (1) compile + first run through `ckc`: exit = the proof-chain verdict.
    let (exit, stderr) = run_ck(&name, &app);
    assert_eq!(
        exit, PROOF_EXIT,
        "the primes stone's `-> Int` main should exit {PROOF_EXIT} (every \
         check in the count / largest-prime / composite / 2 / 4 chain held); \
         stderr was:\n{stderr}"
    );

    let binary = ck_driver::run::work_dir_for(&name).join(app_name);
    assert!(
        binary.is_file(),
        "the linked freestanding binary should exist at {}",
        binary.display()
    );

    // (2) freestanding: empty NEEDED, no undefined symbols, no libc/ck_rt
    // symbols, low KB — the sibling-gate pattern.
    let dynamic = readelf_d(&binary);
    assert!(
        !dynamic.contains("NEEDED"),
        "a freestanding static ELF must have no `NEEDED` entries; `readelf -d` was:\n{dynamic}"
    );
    let undefined = nm_undefined(&binary);
    assert!(
        undefined.trim().is_empty(),
        "a freestanding binary must have no undefined symbols; `nm -u` was:\n{undefined}"
    );
    let symbols = nm_all(&binary);
    for forbidden in ["ck_rt", "printf", "malloc", "__libc"] {
        assert!(
            !symbols.contains(forbidden),
            "a freestanding binary must reference no `{forbidden}` symbol; `nm` contained it"
        );
    }
    let size = std::fs::metadata(&binary).expect("binary metadata").len();
    assert!(
        size < 100 * 1024,
        "a freestanding primes-stone binary should be low KB, was {size} bytes"
    );

    // (3) the measurement: re-exec the linked binary inside the shared
    // container, timing EXACTLY the exec — the sieve's ~3.1M iterations over
    // the 1 MB flag region should be milliseconds of CPU, so the round-trip
    // is dominated by `docker exec` overhead; the figure is REPORTED (the
    // test's `--nocapture`-visible record), not asserted — wall clock on a
    // loaded host is not deterministic enough for an error-level bound.
    let start = Instant::now();
    let exit = exec_in_container(&name, app_name);
    let elapsed = start.elapsed();
    assert_eq!(
        exit, PROOF_EXIT,
        "the re-exec'd primes stone should exit {PROOF_EXIT} again"
    );
    println!(
        "primes: binary {size} bytes, container round-trip {elapsed:?} \
         (sieve to 1,000,000: ~3.1M iterations + docker exec overhead)"
    );

    drop(guard);
}

// -- harness -----------------------------------------------------------------

/// `ckc --container <shared> --work <name> run <app> --stdlib <live>`,
/// returning `(exit_code, stderr)`.
fn run_ck(name: &str, app: &Path) -> (i32, String) {
    let stdlib = repo_root().join("tests").join("corpus").join("stdlib");
    let output = Command::new(ck_binary())
        .args([
            "--container",
            ck_driver::container::TEST_CONTAINER,
            "--work",
            name,
            "run",
        ])
        .arg(app)
        .arg("--stdlib")
        .arg(&stdlib)
        .output()
        .expect("spawn the `ckc` binary");
    (
        output
            .status
            .code()
            .expect("`ck` exited with a status code"),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// `docker exec` the already-linked binary at `/work/<name>/<bin>` in the
/// shared test container (the same exec `ckc run` issues), returning its exit
/// code — the timed re-run that keeps compile time out of the round-trip
/// figure.
fn exec_in_container(name: &str, bin: &str) -> i32 {
    let workdir = format!("/work/{name}");
    let binary = format!("/work/{name}/{bin}");
    let status = Command::new("docker")
        .args([
            "exec",
            "-w",
            &workdir,
            ck_driver::container::TEST_CONTAINER,
            &binary,
        ])
        .status()
        .expect("spawn `docker exec`");
    status.code().expect("the exec'd binary exited with a code")
}

/// `readelf -d <binary>` output (the dynamic section; empty NEEDED is the FS
/// property). Requires host binutils.
fn readelf_d(binary: &Path) -> String {
    let out = Command::new("readelf")
        .arg("-d")
        .arg(binary)
        .output()
        .expect("spawn `readelf`");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// `nm -u <binary>` output (undefined symbols; empty is the FS property).
fn nm_undefined(binary: &Path) -> String {
    let out = Command::new("nm")
        .arg("-u")
        .arg(binary)
        .output()
        .expect("spawn `nm -u`");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// `nm <binary>` output (all symbols; scanned for forbidden libc/`ck_rt` names).
fn nm_all(binary: &Path) -> String {
    let out = Command::new("nm").arg(binary).output().expect("spawn `nm`");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Removes this run's work subdir on drop. The shared container persists across
/// gates (many share it), so teardown only reclaims this run's per-run state.
struct Teardown {
    name: String,
}

impl Teardown {
    fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
        }
    }
}

impl Drop for Teardown {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(ck_driver::run::work_dir_for(&self.name));
    }
}

/// A process-unique work name so concurrent tests never contend.
fn unique_name(prefix: &str) -> String {
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}-{}-{seq}", std::process::id())
}

/// The corpus app directory `<repo>/tests/corpus/<name>`.
fn corpus_app(name: &str) -> PathBuf {
    repo_root().join("tests").join("corpus").join(name)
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

/// Build (once) and locate the `ckc` binary, returning its path.
fn ck_binary() -> PathBuf {
    static BUILD: Once = Once::new();
    BUILD.call_once(|| {
        let workspace = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .expect("workspace root from ck_driver manifest dir")
            .to_path_buf();
        let ok = Command::new(env!("CARGO"))
            .args(["build", "-p", "ckc"])
            .current_dir(&workspace)
            .status()
            .is_ok_and(|s| s.success());
        assert!(ok, "failed to build the `ckc` binary");
    });
    find_near_exe("ckc").expect("`ckc` binary next to the test executable")
}

/// Search the test executable's ancestor directories for a sibling file `name`.
fn find_near_exe(name: &str) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.ancestors()
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}
