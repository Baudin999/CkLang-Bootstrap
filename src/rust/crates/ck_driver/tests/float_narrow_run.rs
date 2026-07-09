//! The **A4b narrow-float** gate (`plan_values.md` §3a/§10 Phase A): `f8` and
//! `f16` are REAL, first-class manifest types (`f8 is not f16 is not f32 is not
//! f64`) whose machine representation is a LOWERED `f32` — there is no IEEE-8
//! machine type and an f16 arithmetic/conversion would otherwise need
//! soft-float libcalls (`__truncsfhf2` / `__extendhfsf2`) a freestanding binary
//! cannot link. `ValueRepr::Scalar(F8)`/`Scalar(F16)` map to Cranelift `F32`, so
//! every f8/f16 literal, arithmetic op, and conversion rides native SSE at the
//! **primitive-op tier** — NOT a floor leaf, so the ISA row-set is unchanged.
//!
//! One fixture, exiting **42**:
//!
//! - `float_narrow` — proves, against **pinned** exactly-representable literals
//!   (2.0 / 1.5 / 0.5 / 0.25 / 4.0, exact in both f32 and f64): an f8 `fadd`, an
//!   f16 `fadd`, an f8→f64 and an f16→f64 widen (`fpromote` from the f32 repr),
//!   and an f64→f8 and an f64→f16 narrow (`fdemote` to the f32 repr). f8↔f16↔f32
//!   pins are repr-identity (a pure type change, no machine op). All six true
//!   complete the exit-42 chain; each failure a DISTINCT non-42 code, so a
//!   broken op, a smeared word, or a wrong direction breaks a different check
//!   and the exit code discriminates.
//!
//! Freestanding "Done when" properties mirror `float_convert_run.rs`: empty
//! NEEDED, empty `nm -u`, no libc/`ck_rt` symbols, and crucially **no
//! soft-float symbol** (`__truncsfhf2` / `__extendhfsf2` — the narrow-width
//! conversions are pure SSE over the f32 repr, `cvtss2sd`/`cvtsd2ss`, never a
//! Cranelift libcall), low KB. Docker + host binutils (`readelf`, `nm`) are
//! hard requirements, so this is not `#[ignore]`d; a process-unique work name
//! plus a `Drop` guard keep it parallel-safe.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};

/// Exit 42 after six proven narrow-float ops (f8/f16 `fadd`, `fpromote`, `fdemote`).
const EXPECTED_EXIT: i32 = 42;

/// Compute f8/f16 arithmetic + conversions and prove every result against a
/// pinned literal — freestanding, no soft-float symbol, exit 42.
#[test]
fn fn_main_computes_narrow_float_ops_to_a_pinned_value() {
    let app_name = "float_narrow";
    let name = unique_name(&format!("ck-{app_name}"));
    let guard = Teardown::new(&name);
    let app = corpus_app(app_name);

    let exit = run_ck(&name, &app);

    // (1) exit code == the value the proven proof-chain reaches.
    assert_eq!(
        exit, EXPECTED_EXIT,
        "the narrow-float `-> Int` main `{app_name}` should exit {EXPECTED_EXIT}"
    );

    // The linked binary lands in the container bind-mount, named after the app dir.
    let binary = ck_driver::run::work_dir_for(&name).join(app_name);
    assert!(
        binary.is_file(),
        "the linked freestanding binary should exist at {}",
        binary.display()
    );

    // (2) empty NEEDED — no dynamic dependency (all ops are native SSE).
    let dynamic = readelf_d(&binary);
    assert!(
        !dynamic.contains("NEEDED"),
        "a freestanding static ELF must have no `NEEDED` entries; `readelf -d` was:\n{dynamic}"
    );

    // (3) no undefined symbols (a soft-float libcall would leave one).
    let undefined = nm_undefined(&binary);
    assert!(
        undefined.trim().is_empty(),
        "a freestanding binary must have no undefined symbols; `nm -u` was:\n{undefined}"
    );

    // (4) no libc / `ck_rt` symbols, and crucially NO soft-float f16 libcall —
    // the narrow widths lower to the native f32 repr, so `__truncsfhf2` /
    // `__extendhfsf2` must never appear (the whole point of the A4b lock).
    let symbols = nm_all(&binary);
    for forbidden in [
        "ck_rt",
        "printf",
        "malloc",
        "__libc",
        "__truncsfhf2",
        "__extendhfsf2",
        "__truncdfhf2",
        "__extendsfdf2",
    ] {
        assert!(
            !symbols.contains(forbidden),
            "a freestanding narrow-float binary must reference no `{forbidden}` symbol; \
             `nm` contained it"
        );
    }

    // (5) low KB.
    let size = std::fs::metadata(&binary).expect("binary metadata").len();
    assert!(
        size < 100 * 1024,
        "a freestanding narrow-float binary should be low KB, was {size} bytes"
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

/// `nm <binary>` output (all symbols; scanned for forbidden libc/`ck_rt`/soft-float names).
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
