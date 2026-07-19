//! The **cross-module trait-impl + scalar-rep `.value`** runtime gate (the
//! slice-8 blocker, `plan_traits.md` §1a / §2, `plan_coherence.md` §1b): an APP
//! module implements a PRELUDE trait and reads a scalar-rep newtype's underlying
//! word — proven end to end, exit **42**.
//!
//! One fixture (`cross_impl_add`):
//!
//! - `Add<A, B, R>` is declared in `Prelude.ck`; the app's `impl Add<Money<USD>,
//!   Money<USD>, Money<USD>>` binds it CROSS-MODULE. Before the project-global
//!   trait-roster fallback, `lookup_trait` saw only the app module's scope, missed,
//!   and silently dropped the impl — the miss surfaced as E0728 at the `a + b`
//!   site. Now the impl registers a real coherence row and `+` routes to it.
//! - `newtype Money<currency: Currency> = i64` has a SCALAR rep, so `a.value` types
//!   as the underlying `i64` (the value IS the one word) and lowers as a
//!   zero-instruction identity retype. `a.value + b.value` resolves the Prelude's
//!   `Add<i64, i64, i64>` (→ `Floor::iadd`); `Money::<USD>(…)` reconstructs.
//!
//! `20 + 22 = 42`, read back through `.value` — a green 42 IS the proof: without the
//! cross-module bind `a + b` would be E0728, without the scalar `.value` it would
//! be E0718 — both compile errors, never a running 42.
//!
//! Freestanding "Done when" properties mirror `tag_dispatch_run.rs`: empty
//! `NEEDED`, empty `nm -u`, no libc/`ck_rt` symbols (a `Money` is one `i64` word;
//! the dispatch is a static, monomorphized direct call — no allocator, no floor
//! leaf), low KB. Docker + host binutils (`readelf`, `nm`) are hard requirements,
//! so this is not `#[ignore]`d; a process-unique work name plus a `Drop` guard keep
//! it parallel-safe and leak-free.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};

/// Exit 42: `(Money::<USD>(20) + Money::<USD>(22)).value` — the app impl of the
/// Prelude's `Add` routed the `+`, and the scalar-rep `.value` read the `i64` word.
const EXPECTED_EXIT: i32 = 42;

/// An app-module `impl Add<Money<USD>, …>` over the Prelude's `Add`, its body
/// reading the scalar-rep `.value`, resolves through `+` and runs — exit 42.
#[test]
fn app_impl_of_prelude_trait_with_scalar_value_end_to_end() {
    let app_name = "cross_impl_add";
    let name = unique_name(&format!("ck-{app_name}"));
    let guard = Teardown::new(&name);
    let app = corpus_app(app_name);

    let exit = run_ck(&name, &app);

    // (1) exit == 42: the cross-module impl bound and the scalar `.value` read.
    assert_eq!(
        exit, EXPECTED_EXIT,
        "the cross-module-impl `-> Int` main `{app_name}` should exit {EXPECTED_EXIT} \
         (20 + 22, read back via `.value`)"
    );

    let binary = ck_driver::run::work_dir_for(&name).join(app_name);
    assert!(
        binary.is_file(),
        "the linked freestanding binary should exist at {}",
        binary.display()
    );

    // (2) empty NEEDED — a `Money` is one `i64` word; dispatch is a direct call.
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

    drop(guard);
}

// -- harness (mirrors `tag_dispatch_run.rs`) ---------------------------------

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

/// Removes this run's work subdir on drop.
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

/// The repo root, four parents above this crate's manifest dir.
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

/// Build (once) and locate the `ckc` binary.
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
