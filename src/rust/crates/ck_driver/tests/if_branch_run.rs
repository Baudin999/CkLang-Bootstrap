//! The **surface `if`** gate: the whole-program contract for the desugar, the
//! one thing the unit-level cells cannot give it.
//!
//! `if` is sugar — the resolver rewrites `if c { t } else { e }` into
//! `match c { g when g -> t, _ -> e }` (`ck_resolve/src/lower/if_lower.rs`),
//! adding no `SyntaxKind`, no `ck_hir::ExprKind`, no `floor_ir` form and no
//! codegen arm. Every other gate for it checks one stage in isolation; only a
//! program that compiles, links and RUNS proves the rewrite survives resolve →
//! typecheck → lower → codegen → link together.
//!
//! One fixture, exiting **42**:
//!
//! - `if_branch` — three conditional shapes, one per function. `grade` is a
//!   five-band `else if` chain (`else` takes a block or another `if`, so a
//!   chain is plain nesting); `clamp` is two `else`-less guards in statement
//!   position, neither carrying a `;` (the `BlockExprStmt` rule — owner
//!   ruling 2026-08-10 — and the `Unit`-valued branch that makes an
//!   `else`-less `if` lower at all); `passing` puts an `if` inside a `for`
//!   body, a merge nested in a loop. `main` is itself a twelve-link `else if`
//!   chain checking all three, so exit 42 pins eleven properties and each
//!   broken one names itself (1..11).
//!
//! Verified by mutation, not just by passing — a gate that would still be
//! green with the construct compiled away is not a gate:
//!
//! | mutation                                        | exit |
//! |-------------------------------------------------|------|
//! | delete `clamp`'s upper guard                     | 9    |
//! | delete the `if` inside `passing`'s `for` body    | 11   |
//! | transpose the first two links of `grade`'s chain | 1    |
//!
//! Freestanding "Done when" properties mirror `for_loop_run.rs`: empty NEEDED,
//! empty `nm -u`, no libc/`ck_rt` symbols, low KB. Docker + host binutils
//! (`readelf`, `nm`) are hard requirements, so this is not `#[ignore]`d; a
//! process-unique work name plus a `Drop` guard keep it parallel-safe and
//! leak-free.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};

/// The proof chain's all-hold exit code (each broken property has its own
/// distinct code, 1..11).
const EXPECTED_EXIT: i32 = 42;

/// An `else if` chain, two `else`-less statement guards, and an `if` inside a
/// `for` body all run for real — freestanding.
#[test]
fn fn_main_runs_an_else_if_chain_a_guard_and_a_branch_inside_a_loop() {
    let app_name = "if_branch";
    let name = unique_name(&format!("ck-{app_name}"));
    let guard = Teardown::new(&name);
    let app = corpus_app(app_name);

    let exit = run_ck(&name, &app);

    // (1) exit code == the proof chain: the five grade bands and both of their
    // boundary scores, all three `clamp` edges, and the loop's filtered count.
    assert_eq!(
        exit, EXPECTED_EXIT,
        "`{app_name}`'s `-> Int` main should exit {EXPECTED_EXIT} (five `else if` \
         bands plus the 90/89 boundary pair, `clamp` below / above / inside its \
         range, and 3 of 5 scores passing the in-loop filter); a non-42 code \
         names the broken property (1..11)"
    );

    // The linked binary lands in the container bind-mount, named after the app dir.
    let binary = ck_driver::run::work_dir_for(&name).join(app_name);
    assert!(
        binary.is_file(),
        "the linked freestanding binary should exist at {}",
        binary.display()
    );

    // (2) empty NEEDED — no dynamic dependency. A branch is a CFG edge; the
    // desugar reaches no runtime at all.
    let dynamic = readelf_d(&binary);
    assert!(
        !dynamic.contains("NEEDED"),
        "a freestanding static ELF must have no `NEEDED` entries; `readelf -d` was:\n{dynamic}"
    );

    // (3) no undefined symbols.
    let undefined = nm_undefined(&binary);
    assert!(
        undefined.trim().is_empty(),
        "a freestanding binary must have no undefined symbols; `nm -u` was:\n{undefined}"
    );

    // (4) no libc / `ck_rt` symbols.
    let symbols = nm_all(&binary);
    for forbidden in ["ck_rt", "printf", "malloc", "__libc"] {
        assert!(
            !symbols.contains(forbidden),
            "a freestanding binary must reference no `{forbidden}` symbol; `nm` contained it"
        );
    }

    // (5) low KB.
    let size = std::fs::metadata(&binary).expect("binary metadata").len();
    assert!(
        size < 100 * 1024,
        "a freestanding branching binary should be low KB, was {size} bytes"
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
