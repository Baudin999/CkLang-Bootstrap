//! The **B1 integer width-conversion** gate (`plan_values.md` §3b/§10 Phase B):
//! the value turbofish `expr::<T>` — the universal pin on a value — narrows an
//! integer (`Int -> u8` via Cranelift `ireduce`) and widens one (`u8 -> Int`
//! via `uextend`, `i8 -> Int` via `sextend`) at the **primitive-op tier** — NOT
//! a floor leaf, so the ISA row-set is unchanged. It rides the SAME generic
//! `ScalarConvert` node the float family uses (A4) — B1 added only the new
//! `LeafRepr` integer tags plus the integer arm of `apply_scalar_convert`, no
//! new node kinds and no new codegen functions. The pin uses the canonical
//! **lowercase** scalar spelling (`::<u8>` / `::<i8>`; A4c).
//!
//! One fixture, exiting **42**:
//!
//! - `int_convert` — a gate that cannot pass trivially. It narrows `511` to a
//!   byte and widens it back: a genuine `ireduce` yields `255`, while an
//!   identity fold (no conversion) would keep `511` — so `c == 255` is the
//!   load-bearing proof the pin actually converts. It then reaches the SAME
//!   `0xFF` byte both as an unsigned `u8` (`uextend` → 255) and a signed `i8`
//!   (`sextend` → -1) and requires BOTH distinct results, so the zero-vs-sign
//!   extend is proven distinct — one extend op cannot satisfy both. A same-width
//!   `::<Int>` pin round-trips unchanged (identity fold). All four checks
//!   complete the exit-42 chain; a wrong direction or a wrong extend breaks a
//!   distinct check.
//!
//! Freestanding "Done when" properties mirror `float_arith_run.rs`: empty
//! NEEDED, empty `nm -u`, no libc/`ck_rt` symbols (integer widen/narrow is
//! native x86 — `movzx`/`movsx`/`mov` — with no Cranelift libcall), low KB.
//! Docker + host binutils (`readelf`, `nm`) are hard requirements, so this is
//! not `#[ignore]`d; a process-unique work name plus a `Drop` guard keep it
//! parallel-safe.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};

/// Exit 42 after a proven truncation round-trip plus distinct zero-/sign-extend
/// results (`ireduce`/`uextend`/`sextend`).
const EXPECTED_EXIT: i32 = 42;

/// Convert integer widths and prove the conversion is GENUINE — `511` truncates
/// to a byte and back to `255`, and the `0xFF` byte widens distinctly as `u8`
/// (255) and `i8` (-1) — freestanding, exit 42.
#[test]
fn fn_main_converts_int_widths_to_a_pinned_value() {
    let app_name = "int_convert";
    let name = unique_name(&format!("ck-{app_name}"));
    let guard = Teardown::new(&name);
    let app = corpus_app(app_name);

    let exit = run_ck(&name, &app);

    // (1) exit code == the value the proven conversion proof-chain reaches.
    assert_eq!(
        exit, EXPECTED_EXIT,
        "the integer-conversion `-> Int` main `{app_name}` should exit {EXPECTED_EXIT}"
    );

    // The linked binary lands in the container bind-mount, named after the app dir.
    let binary = ck_driver::run::work_dir_for(&name).join(app_name);
    assert!(
        binary.is_file(),
        "the linked freestanding binary should exist at {}",
        binary.display()
    );

    // (2) empty NEEDED — no dynamic dependency (widen/narrow is native x86).
    let dynamic = readelf_d(&binary);
    assert!(
        !dynamic.contains("NEEDED"),
        "a freestanding static ELF must have no `NEEDED` entries; `readelf -d` was:\n{dynamic}"
    );

    // (3) no undefined symbols (a libcall would leave one).
    let undefined = nm_undefined(&binary);
    assert!(
        undefined.trim().is_empty(),
        "a freestanding binary must have no undefined symbols; `nm -u` was:\n{undefined}"
    );

    // (4) no libc / `ck_rt` symbols (integer widen/narrow is a native
    // `movzx`/`movsx`/`mov`, so no Cranelift libcall either).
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
        "a freestanding integer-conversion binary should be low KB, was {size} bytes"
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
