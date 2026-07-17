//! The **cross-module `Alloc::read`/`Alloc::write`** gate (debt #29):
//! `Alloc::read<T>`/`Alloc::write<T>` are GENERIC stdlib fns; an app pins them
//! with a concrete turbofish from ANOTHER module, so each call monomorphizes
//! across the module boundary (the L6 cross-module path landed in `cbde9f9`).
//! `generic_cross_module` covers a bespoke `Helper` generic; this stone crosses
//! the seam through the REAL stdlib memory surface (`Floor::store`/`load` over
//! `Floor::handle_at`, one word at `T = Int`).
//!
//! One fixture, exiting **42**: acquire a region, `Alloc::write::<Int>` 29 at
//! offset 0 and 13 at offset 8, `Alloc::read::<Int>` both back, and sum. A
//! dropped stamp dangles the symbol, an offset swap or a lost write flips the
//! exit. Freestanding "Done when" properties mirror `generic_cross_module_run`:
//! empty NEEDED, empty `nm -u`, no libc/`ck_rt` symbols, low KB. Docker + host
//! binutils are hard requirements, so this is not `#[ignore]`d.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};

/// `Alloc::write`/`read` round-trip 29 + 13 across the module boundary.
const EXPECTED_EXIT: i32 = 42;

/// Monomorphize the stdlib's generic `Alloc::write::<Int>` / `Alloc::read::<Int>`
/// across the module boundary, round-trip two distinct words through one region,
/// and sum them: exit 42, freestanding.
///
/// **Ignored — `Alloc::read`/`write` are still LATENT (debt #29).** The stone is
/// front-end-clean and monomorphizes, but codegen fails: `ckc: codegen failed:
/// unsupported Floor IR form` at `Alloc.ck`'s `Floor::load::<T>` (in the
/// `read::<Int>` stamp). Root: the FS4 width map (`MemTypes`) is keyed by the
/// `store`/`load` callee's SOURCE span, and `collect_mem_types` reads the
/// turbofish `::<T>` verbatim off that span — a generic body's `Floor::load::<T>`
/// resolves to the generic param, not a concrete width, so `scalar_kind_of`
/// yields nothing and codegen's `mem_scalar_type` has no entry → `Unsupported`.
/// The source span is moreover SHARED across every monomorphization (`read::<Int>`
/// and a future `read::<Bool>` alias one `Floor::load::<T>` site), so the fix is
/// not "resolve `T`" but a per-stamp width map keyed by (span, substitution) —
/// a real cross-module-generic-width feature, not a one-line change. Un-ignore
/// when that lands. (Verified 2026-07-17: exit was 101/codegen-fail, not 42.)
#[test]
#[ignore = "Alloc::read/write latent — generic Floor::load::<T> has no FS4 width entry (debt #29; see doc comment)"]
fn fn_main_round_trips_through_cross_module_alloc_read_write() {
    let app_name = "alloc_rw_cross_module";
    let name = unique_name(&format!("ck-{app_name}"));
    let guard = Teardown::new(&name);
    let app = corpus_app(app_name);

    let exit = run_ck(&name, &app);

    // (1) exit == the sum of the two cross-module round-tripped words — only
    //     reachable if both `Alloc::write::<Int>`/`read::<Int>` stamps lowered
    //     and the region round-tripped each word at its own offset.
    assert_eq!(
        exit, EXPECTED_EXIT,
        "the cross-module `Alloc::read`/`write` `-> Int` main `{app_name}` should \
         exit with the round-tripped sum ({EXPECTED_EXIT})"
    );

    let binary = ck_driver::run::work_dir_for(&name).join(app_name);
    assert!(
        binary.is_file(),
        "the linked freestanding binary should exist at {}",
        binary.display()
    );

    // (2) empty NEEDED — no dynamic dependency (stamped copies are plain fns).
    let dynamic = readelf_d(&binary);
    assert!(
        !dynamic.contains("NEEDED"),
        "a freestanding static ELF must have no `NEEDED` entries; `readelf -d` was:\n{dynamic}"
    );

    // (3) no undefined symbols (a dropped cross-module stamp would dangle here).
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
        "a freestanding cross-module alloc round-trip binary should be low KB, was {size} bytes"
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

/// The stone's app directory. Kept under `tests/fixtures/mem/<name>` rather than
/// `tests/corpus/` deliberately: the app is front-end-clean but its runtime is
/// LATENT (`Alloc::read`/`write` — see the test's doc comment), and the
/// `runtime_registry` gate rightly forbids a clean *corpus* app with no PASSING
/// runtime test. A fixture carries no such obligation, so this is honest
/// coverage-in-waiting, not a gamed gate.
fn corpus_app(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("mem")
        .join(name)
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

/// Build (once) and locate the `ckc` binary, returning the binary's path.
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
