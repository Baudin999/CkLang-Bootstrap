//! The **A4/A4c float width-conversion** gate (`plan_values.md` §3a/§10 Phase
//! A): the value turbofish `expr::<T>` — the universal pin on a value — narrows
//! a float (`f64 -> f32` via Cranelift `fdemote`) and widens one (`f32 -> f64`
//! via `fpromote`) at the **primitive-op tier** — NOT a floor leaf, so the ISA
//! row-set is unchanged. The pin uses the canonical **lowercase** scalar
//! spelling (`::<f32>` / `::<f64>`; A4c).
//!
//! One fixture, exiting **42**:
//!
//! - `float_convert` — a **precision-loss** gate that cannot pass trivially
//!   (A4c). It narrows `0.1` (INEXACT in f32) to f32 and widens it back: the
//!   f64 -> f32 -> f64 round-trip must **break equality** (`b == 0.1` is
//!   FALSE) — proof the `::<f32>` pin genuinely converts and does not silently
//!   fold to identity (the pre-A4c defect, which kept everything f64 so
//!   `12.0 == 12.0` passed with no `fdemote`/`fpromote` emitted). A same-width
//!   `n == 0.1::<f32>` is TRUE (the narrow lands the right f32) and an EXACT
//!   `0.5` round-trip is TRUE (exactly-representable values survive), so the
//!   gate discriminates in BOTH directions — neither "always identity" nor
//!   "always corrupt" can satisfy it. All three complete the exit-42 chain; a
//!   wrong direction or a smeared word breaks a distinct check.
//!
//! Freestanding "Done when" properties mirror `float_arith_run.rs`: empty
//! NEEDED, empty `nm -u`, no libc/`ck_rt` symbols (the conversions are pure SSE
//! — `cvtsd2ss`/`cvtss2sd` — with no Cranelift libcall), low KB. Docker + host
//! binutils (`readelf`, `nm`) are hard requirements, so this is not `#[ignore]`d;
//! a process-unique work name plus a `Drop` guard keep it parallel-safe.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};

/// Exit 42 after a proven precision-losing round-trip plus a preserved exact
/// one (`fdemote`/`fpromote`).
const EXPECTED_EXIT: i32 = 42;

/// Convert float widths and prove the conversion is GENUINE — an inexact-in-f32
/// value (`0.1`) round-trips with precision loss while an exact one (`0.5`)
/// survives — freestanding, exit 42.
#[test]
fn fn_main_converts_float_widths_to_a_pinned_value() {
    let app_name = "float_convert";
    let name = unique_name(&format!("ck-{app_name}"));
    let guard = Teardown::new(&name);
    let app = corpus_app(app_name);

    let exit = run_ck(&name, &app);

    // (1) exit code == the value the proven conversion proof-chain reaches.
    assert_eq!(
        exit, EXPECTED_EXIT,
        "the float-conversion `-> Int` main `{app_name}` should exit {EXPECTED_EXIT}"
    );

    // The linked binary lands in the container bind-mount, named after the app dir.
    let binary = ck_driver::run::work_dir_for(&name).join(app_name);
    assert!(
        binary.is_file(),
        "the linked freestanding binary should exist at {}",
        binary.display()
    );

    // (2) empty NEEDED — no dynamic dependency (conversions are native SSE).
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

    // (4) no libc / `ck_rt` symbols (and no Cranelift float libcall).
    let symbols = nm_all(&binary);
    for forbidden in [
        "ck_rt",
        "printf",
        "malloc",
        "__libc",
        "__truncsfhf2",
        "__extendhfsf2",
    ] {
        assert!(
            !symbols.contains(forbidden),
            "a freestanding binary must reference no `{forbidden}` symbol; `nm` contained it"
        );
    }

    // (5) low KB.
    let size = std::fs::metadata(&binary).expect("binary metadata").len();
    assert!(
        size < 100 * 1024,
        "a freestanding float-conversion binary should be low KB, was {size} bytes"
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
