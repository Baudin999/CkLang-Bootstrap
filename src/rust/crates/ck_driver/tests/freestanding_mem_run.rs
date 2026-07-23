//! The **FS4** gate (`docs/stdlib.md` §8, Phase FS-3, the Memory floor): a `-> Int`
//! `fn main` mmaps a region, **stores then loads** a value through the machine-op
//! leaves, munmaps, and the loaded value is observable as the process exit code —
//! freestanding, no libc, no Rust std, no `ck_rt`.
//!
//! HONEST cross-mmap round-trip: the store and load are split into `put` and
//! `get`, each taking the region BY VALUE and recomputing `Floor::address_at(r,
//! 4096)` in its OWN frame. Under the dropped-base bug (`address_at` = &frame + at)
//! `put` and `get` would address two DIFFERENT stack frames, so `get` would read
//! garbage — not 42; only a `address_at` that reads `r.offset` makes both resolve
//! to the SAME mmap address (the non-zero offset also proves it is added on top
//! of `r.offset`). `Floor::store`/`load`/`address_at` lower to single Cranelift
//! ops; `Alloc::os_acquire`/`os_release` lower to `mmap`(9)/`munmap`(11) via the
//! hand-asm `ck_syscall` trampoline. The crt `_start` forwards `ck_entry`'s
//! `i64` return to `exit_group`, so:
//!
//!   **exit code == the stored value (42)** proves the round-trip really crossed
//!   mmapped memory; a `munmap` that faulted would abort before the tail, so 42
//!   also proves `os_release` ran.
//!
//! The remaining assertions are the doc's "Done when" no-libc properties, matching
//! `freestanding_log_run.rs`: empty `NEEDED`, empty `nm -u`, no libc/`ck_rt`
//! symbols, low KB. Resolves against the **live** freestanding stdlib
//! (`tests/corpus/stdlib`, which ships `Alloc.ck`/`Alloc.ckh`).
//!
//! Docker + host binutils (`readelf`, `nm`) are hard requirements, so this is not
//! `#[ignore]`d; a process-unique container name plus a `Drop` guard keep it
//! parallel-safe and leak-free.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};

/// The value `roundtrip` stores then loads — the observed exit code.
const EXPECTED_EXIT: i32 = 42;

/// A `-> Int` `fn main` round-trips a value through an mmapped region (store then
/// load via the machine-op leaves), munmaps, and exits with the loaded value; the
/// linked binary is freestanding (empty NEEDED, no undefined symbols, no
/// libc/`ck_rt` symbols, low KB).
#[test]
fn fn_main_round_trips_memory_freestanding() {
    let name = unique_name("ck-freestanding-mem");
    let guard = Teardown::new(&name);
    let app = corpus_app("freestanding_mem");

    let exit = run_ck(&name, &app);

    // (1) exit code == the stored value — proves the store/load round-trip crossed
    // memory (and that the leading acquire→release munmap did not fault).
    assert_eq!(
        exit, EXPECTED_EXIT,
        "the freestanding memory round-trip should exit with the stored value ({EXPECTED_EXIT})"
    );

    // The linked binary lands in the container bind-mount, named after the app dir.
    let binary = ck_driver::run::work_dir_for(&name).join("freestanding_mem");
    assert!(
        binary.is_file(),
        "the linked freestanding binary should exist at {}",
        binary.display()
    );

    // (2) empty NEEDED — no dynamic dependency.
    let dynamic = readelf_d(&binary);
    assert!(
        !dynamic.contains("NEEDED"),
        "a freestanding static ELF must have no `NEEDED` entries; `readelf -d` was:\n{dynamic}"
    );

    // (3) no undefined symbols — every reference (incl. `ck_syscall`) is resolved.
    let undefined = nm_undefined(&binary);
    assert!(
        undefined.trim().is_empty(),
        "a freestanding binary must have no undefined symbols; `nm -u` was:\n{undefined}"
    );

    // (4) no libc / `ck_rt` symbols — the binary references no external floor.
    let symbols = nm_all(&binary);
    for forbidden in ["ck_rt", "printf", "malloc", "__libc"] {
        assert!(
            !symbols.contains(forbidden),
            "a freestanding binary must reference no `{forbidden}` symbol; `nm` contained it"
        );
    }

    // (5) low KB — nothing like the ~2.1 MB libc floor.
    let size = std::fs::metadata(&binary).expect("binary metadata").len();
    assert!(
        size < 100 * 1024,
        "a freestanding memory binary should be low KB, was {size} bytes"
    );

    drop(guard);
}

// -- harness -----------------------------------------------------------------

/// `ckc --container <name> run <app> --stdlib <repo>/tests/corpus/stdlib`,
/// returning the process exit code. FS4 resolves against the **live** freestanding
/// stdlib (which ships `Alloc.ck`/`Alloc.ckh`).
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
