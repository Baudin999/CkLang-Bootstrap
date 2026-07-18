//! The **S7 tuple-lowering stone**: a `(| … |)` tuple VALUE, built from a
//! positional literal, crosses a user-`fn` boundary BY VALUE in both directions
//! as its ordered flattened word sequence — the SAME FC-a word-list ABI a
//! `record` crosses by (`plan_values_02.md` §4/§4a). A tuple is an unnamed
//! record over its ordered components (§2a: labels are naming, layout is
//! positional), so it rides the record frame law, not a tuple-only path.
//!
//! The app (`tests/corpus/tuple_fn_cross`) declares
//! `fn pair(a, b) -> (| x: Int, y: Int |) = (| a, b |)` (the literal lowers to a
//! two-`Int` positional frame and returns by value),
//! `fn sink(t: (| x: Int, y: Int |), out: Int) -> Int = out` (a tuple PARAM
//! repacked into the callee's own frame), and `fn main` builds `p = pair(20, 22)`
//! (the RETURN crossing — the caller unpacks the two words into its own frame),
//! then `sink(p, 42)` (the ARG crossing — flatten + repack). Exit is `out`.
//!
//! **Exit code == 42** gates the tuple ABI's self-consistency end to end: a
//! broken crossing (a dropped/extra word, a wrong signature, a dangling frame
//! pointer) surfaces as a Cranelift signature mismatch at compile or a crash at
//! run, never a silent wrong exit. This stone does NOT prove reading a component
//! back out (`p.x`) — tuple field PROJECTION types to `Unknown` at this HEAD and
//! lands with the concurrent slice — so the exit value is sourced from a plain
//! scalar (`out`), never faked from the tuple's bytes.
//!
//! Docker + host binutils are hard requirements (mirroring `record_fn_cross_run.rs`),
//! so this is not `#[ignore]`d; a process-unique work name plus a `Drop` guard
//! keep it parallel-safe.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};

/// Exit 42: `sink(pair(20, 22), 42)` returns `out` after the two tuple crossings.
const EXPECTED_EXIT: i32 = 42;

/// A `-> Int` main round-trips a tuple value through a call by value in both
/// directions (return + arg), then exits 42 — freestanding, proving a tuple
/// lowers and crosses a `fn` boundary as a word-list.
#[test]
fn fn_main_roundtrips_a_tuple_through_a_call_by_value() {
    let app_name = "tuple_fn_cross";
    let name = unique_name(&format!("ck-{app_name}"));
    let guard = Teardown::new(&name);
    let app = corpus_app(app_name);

    let exit = run_ck(&name, &app);

    // (1) exit code == `out`, reached only if both tuple crossings executed.
    assert_eq!(
        exit, EXPECTED_EXIT,
        "the tuple round-trip `-> Int` main `{app_name}` should exit {EXPECTED_EXIT} \
         (proving `(| a, b |)` lowered and crossed a `fn` boundary as a word-list)"
    );

    // The linked binary lands in the container bind-mount, named after the app dir.
    let binary = ck_driver::run::work_dir_for(&name).join(app_name);
    assert!(
        binary.is_file(),
        "the linked freestanding binary should exist at {}",
        binary.display()
    );

    // (2) empty NEEDED — no dynamic dependency (the whole app is native x86).
    let dynamic = readelf_d(&binary);
    assert!(
        !dynamic.contains("NEEDED"),
        "a freestanding static ELF must have no `NEEDED` entries; `readelf -d` was:\n{dynamic}"
    );

    // (3) no undefined symbols (the tuple crossing inlines/calls only emitted code).
    let undefined = nm_undefined(&binary);
    assert!(
        undefined.trim().is_empty(),
        "a freestanding binary must have no undefined symbols; `nm -u` was:\n{undefined}"
    );

    drop(guard);
}

// -- harness -----------------------------------------------------------------

/// `ckc --container <shared> --work <name> run <app> --stdlib <repo>/tests/corpus/stdlib`,
/// returning the process exit code.
fn run_ck(name: &str, app: &Path) -> i32 {
    let stdlib = repo_root().join("tests").join("corpus").join("stdlib");
    let status = Command::new(ck_binary())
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
        .status()
        .expect("spawn the `ckc` binary");
    status.code().expect("`ck` exited with a status code")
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
