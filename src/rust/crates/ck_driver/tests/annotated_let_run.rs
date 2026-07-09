//! The **B4b annotated-let** gate (`plan_values.md` §4/§10 Phase B): a type
//! ANNOTATION on a `let` is a DEFINITION (owner 2026-07-09 — annotation is a
//! definition, the turbofish `::<T>` is a conversion). `let x: u8 = 1` now
//! DEFINES a `u8` binding and runs end-to-end: the annotation PINS the
//! initializer literal to its scalar family exactly as the value turbofish would
//! (`let x: u8 = 1` ≡ `let x = 1::<u8>`), so the literal lowers as a genuine
//! narrow const and crosses/compares at its REAL width. A pure checker-side pin
//! over the ONE generic scalar tier — no new node, no per-type arm, no floor
//! leaf; the ISA row-set stays 23. Synthesis-only is preserved (only the direct
//! initializer literal is pinned, never a sub-expression).
//!
//! One fixture, exiting **42**, using ONLY the annotated definition form (NO
//! turbofish anywhere — a green exit proves the ANNOTATION does the pinning):
//!
//! - `annotated_let` — defines `let x: u8 = 1`, `let n: i16 = 300`,
//!   `let w: u32 = 70000`, `let c: Char = 'a'`, `let flag: Bool = true` (and
//!   independent twins), proving each scalar family's annotation pins its literal
//!   to the genuine width by a full-width `==` in a `match` (300 and 70000 exceed
//!   a byte / a `u16`, so a truncated pin would flip a check). The annotated
//!   `u32` `w` crosses `fn id32(v: u32) -> u32` (param + return, one 4-byte word)
//!   — a failed pin would make `w` an `Int`, not assignable to the `u32` param,
//!   so the crossing forces the definition to have genuinely pinned to `u32`.
//!   All six checks true complete the exit-42 chain; mutating one operand flips a
//!   distinct non-42 exit.
//!
//! Freestanding "Done when" properties mirror `char_scalar_run.rs`: empty NEEDED,
//! empty `nm -u`, no libc/`ck_rt` symbols (the scalar ops are pure native
//! Cranelift `iconst`/`icmp` — no libcall), low KB. Docker + host binutils
//! (`readelf`, `nm`) are hard requirements, so this is not `#[ignore]`d; a
//! process-unique work name plus a `Drop` guard keep it parallel-safe and
//! leak-free.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};

/// Exit 42 after six proven annotated-definition properties (a `u8`, `i16`,
/// `u32`, `Char`, and `Bool` binding each defined by its `let x: T = literal`
/// annotation, plus an annotated `u32` crossing a fn boundary as param+return).
const EXPECTED_EXIT: i32 = 42;

/// Exercise the annotated `let x: T = literal` DEFINITION form for every scalar
/// family — each literal pinned to its annotation, compared at its real width,
/// and one crossing a `fn` boundary — proven freestanding, exit 42.
#[test]
fn fn_main_defines_scalar_lets_by_annotation_end_to_end() {
    let app_name = "annotated_let";
    let name = unique_name(&format!("ck-{app_name}"));
    let guard = Teardown::new(&name);
    let app = corpus_app(app_name);

    let exit = run_ck(&name, &app);

    // (1) exit code == the value the proven annotated-definition chain sums to.
    assert_eq!(
        exit, EXPECTED_EXIT,
        "the annotated-let `-> Int` main `{app_name}` should exit {EXPECTED_EXIT}"
    );

    // The linked binary lands in the container bind-mount, named after the app dir.
    let binary = ck_driver::run::work_dir_for(&name).join(app_name);
    assert!(
        binary.is_file(),
        "the linked freestanding binary should exist at {}",
        binary.display()
    );

    // (2) empty NEEDED — no dynamic dependency (scalar ops are native Cranelift,
    // no allocator, no floor leaf).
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

    // (4) no libc / `ck_rt` symbols (and no Cranelift libcall).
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
        "a freestanding annotated-let binary should be low KB, was {size} bytes"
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

/// Build (once) and locate the `ckc` binary plus its floor library / crt object,
/// returning the binary's path.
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
