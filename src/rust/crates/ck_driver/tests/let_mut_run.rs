//! The **`let mut` + `with mut` local-mutation** gate (`docs/syntax.md` ·
//! "Mutation: `with` and `with mut`"): a mutable scalar local binds with
//! `let mut` and is rebound in place with `with mut`, freestanding — no libc, no
//! Rust std, no `ck_rt` — and the returned `Int` is the exit code.
//!
//! Two apps, one law. A `let mut` local is a REGISTER value threaded through
//! Floor-IR block params (owner ruling, 2026-07-18 option b): a read is a `Ref`
//! (no `Load`), a `with mut` an SSA rebind (no `Store`), and every in-scope
//! mutable local threads through loop heads / match merges as a block param
//! (`ck_lower::mut_lower`); codegen is untouched (the pass emits ordinary block
//! params). Actor `state` fields keep the store law (memory):
//!
//! * `let_mut_local` — the straight-line rebind `i with mut 6; i with mut i + 1`
//!   → **exit 7** (the retired aspirational stone).
//! * `let_mut_loops` — the loop-carried shapes: a counter + accumulator across a
//!   `while<N>` back-edge, a mutation INSIDE a `match` arm (threaded through the
//!   arms' merge), a mut threaded through TWO nested loop heads, and an
//!   accumulator READ AFTER the loop (its value rides the head param out past
//!   the loop exit). Every check holds → **exit 42**.
//!
//! Docker + host binutils (`readelf`, `nm`) are hard requirements, so these are
//! not `#[ignore]`d; a process-unique container name plus a `Drop` guard keep
//! them parallel-safe and leak-free.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};

/// The straight-line rebind `let mut i = 3; i with mut 6; i with mut i + 1; i`
/// exits with the mutated value, freestanding.
#[test]
fn let_mut_local_straight_line_rebind_freestanding() {
    assert_freestanding_run("let_mut_local", "ck-let-mut-local", 7);
}

/// The loop-carried shapes — counter/accumulator, match-arm mutation, nested
/// while, and a value escaping the loop exit — all hold, so the proof chain
/// exits 42, freestanding.
#[test]
fn let_mut_loops_carries_locals_across_while_and_match_and_nested() {
    assert_freestanding_run("let_mut_loops", "ck-let-mut-loops", 42);
}

/// Compile + run `app` through `ckc`, assert the exit code, then assert the
/// freestanding "Done when" properties (empty NEEDED, no undefined symbols, no
/// libc/`ck_rt` symbols, low KB) — the shared `let_int_run` shape.
fn assert_freestanding_run(app: &str, prefix: &str, expected_exit: i32) {
    let name = unique_name(prefix);
    let guard = Teardown::new(&name);
    let app_dir = corpus_app(app);

    let exit = run_ck(&name, &app_dir);
    assert_eq!(
        exit, expected_exit,
        "`{app}`'s `-> Int` main should exit {expected_exit} (the value carried \
         through its `let mut` locals)"
    );

    let binary = ck_driver::run::work_dir_for(&name).join(app);
    assert!(
        binary.is_file(),
        "the linked freestanding binary should exist at {}",
        binary.display()
    );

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
        "a freestanding `{app}` binary should be low KB, was {size} bytes"
    );

    drop(guard);
}

// -- harness -----------------------------------------------------------------

/// `ckc --container <name> run <app> --stdlib <repo>/tests/corpus/stdlib`,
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

/// A process-unique container name so concurrent tests never contend.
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
