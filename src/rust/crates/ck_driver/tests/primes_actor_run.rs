//! The **actor-hosted primes gate** — the `corpus/primes` sieve of
//! Eratosthenes to 1,000,000, but HOSTED IN AN ACTOR instead of a bare
//! `fn main` (the `scheduler_tick` / `actor_state` crash-or-clean idiom). The
//! computation is byte-for-byte the `primes` stone (~3.1M `while<N>`
//! iterations over a 1,000,001-byte `Memory` region; no `/`, no `%`, no bit
//! ops, no in-loop allocation), but the five proof properties become
//! CRASH-OR-CLEAN raises: each broken invariant raises its own `SieveBroken`
//! variant (exit 101), so a clean run — every property held — is **exit 0**.
//! `count == 78498` (pi(10^6)) plus four marked/unmarked spot checks (999,983
//! unmarked, 999,981 marked, 2 unmarked, 4 marked) all holding is exactly what
//! exit 0 proves here.
//!
//! Because an actor boots, the run rides the ordinary supervised lifecycle
//! (`Supervisor::run`) and stamps the meta stream. This gate asserts the clean
//! exit, the freestanding sibling-gate properties (empty `NEEDED`, empty
//! `nm -u`, no libc/`ck_rt` symbols, low KB), and REPORTS the timed container
//! re-exec of the linked binary (the `primes_run.rs` measurement pattern —
//! compile time kept out by re-exec'ing).
//!
//! Docker + host binutils are hard requirements, so this is not `#[ignore]`d;
//! a process-unique work name plus a `Drop` guard keep it parallel-safe.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Instant;

/// The clean-run exit: every crash-or-clean guard held (each `want_*` returned
/// 0, no `SieveBroken` raise). A broken sieve or a wrong count exits 101.
const CLEAN_EXIT: i32 = 0;

/// The actor-hosted byte-flag sieve of Eratosthenes to 1,000,000: the known
/// prime count plus four marked/unmarked spot checks, each a crash-or-clean
/// guard — a clean run (all five held) is exit 0, freestanding, and the
/// ~3.1M-iteration run's container round-trip reported.
#[test]
fn actor_sieves_a_million_and_lands_the_known_prime_count_crash_or_clean() {
    let app_name = "primes_actor";
    let name = unique_name(&format!("ck-{app_name}"));
    let guard = Teardown::new(&name);
    let app = corpus_app(app_name);

    // (1) compile + first run through `ckc`: crash-or-clean — exit 0 IS the
    // proof that every `want_*` guard held (any falsified property raises its
    // own `SieveBroken` variant, exit 101).
    let (exit, stderr) = run_ck(&name, &app);
    assert_eq!(
        exit, CLEAN_EXIT,
        "the actor sieve is crash-or-clean: exit {CLEAN_EXIT} means every guard \
         held (count == 78498, 999983 unmarked, 999981 marked, 2 unmarked, 4 \
         marked); a broken property raises `SieveBroken` (exit 101). stderr \
         was:\n{stderr}"
    );

    let binary = ck_driver::run::work_dir_for(&name).join(app_name);
    assert!(
        binary.is_file(),
        "the linked freestanding binary should exist at {}",
        binary.display()
    );

    // (2) freestanding: empty NEEDED, no undefined symbols, no libc/ck_rt
    // symbols, low KB — the sibling-gate pattern.
    assert_freestanding(&binary);

    // (3) the measurement: re-exec the linked binary inside the shared
    // container, timing EXACTLY the exec — the sieve is pure CPU over one
    // mmap'd megabyte, so the round-trip is dominated by `docker exec`
    // overhead; the figure is REPORTED, not asserted (wall clock on a loaded
    // host is not deterministic enough for an error-level bound).
    let start = Instant::now();
    let exit = exec_in_container(&name, app_name);
    let elapsed = start.elapsed();
    assert_eq!(
        exit, CLEAN_EXIT,
        "the re-exec'd actor sieve should exit {CLEAN_EXIT} again"
    );
    let size = std::fs::metadata(&binary).expect("binary metadata").len();
    println!(
        "primes_actor: binary {size} bytes, container round-trip {elapsed:?} \
         (actor-hosted sieve to 1,000,000 + docker exec overhead)"
    );

    drop(guard);
}

// -- harness -----------------------------------------------------------------

/// The freestanding acceptance properties: empty NEEDED, no undefined symbols,
/// no libc/`ck_rt` symbols, low KB.
fn assert_freestanding(binary: &Path) {
    let dynamic = readelf_d(binary);
    assert!(
        !dynamic.contains("NEEDED"),
        "a freestanding static ELF must have no `NEEDED` entries; `readelf -d` was:\n{dynamic}"
    );
    let undefined = nm_undefined(binary);
    assert!(
        undefined.trim().is_empty(),
        "a freestanding binary must have no undefined symbols; `nm -u` was:\n{undefined}"
    );
    let symbols = nm_all(binary);
    for forbidden in ["ck_rt", "printf", "malloc", "__libc"] {
        assert!(
            !symbols.contains(forbidden),
            "a freestanding binary must reference no `{forbidden}` symbol; `nm` contained it"
        );
    }
    let size = std::fs::metadata(binary).expect("binary metadata").len();
    assert!(
        size < 100 * 1024,
        "a freestanding actor-sieve binary should be low KB, was {size} bytes"
    );
}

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
/// shared test container, returning its exit code — the timed re-run that
/// keeps compile time out of the round-trip figure.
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
