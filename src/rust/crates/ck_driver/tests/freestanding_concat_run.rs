//! The **FS5-Arena** headline gate (`docs/stdlib.md` §8, plan.md §3 row 8): the
//! FIRST **runtime String construction in a freestanding binary**.
//!
//! `fn main` builds a String at runtime — `let s = "Hi, " + "ck";` — and
//! writes it to stdout. The LC4 concat desugaring needs a fresh arena block
//! for the result, and before this slice that allocation bottomed out in the
//! Rust `ck_rt_alloc` leaf (a libc-linked symbol), so the shape could not
//! link freestanding at all. Now the pass retargets the allocation to an
//! ordinary `Call` on the **CkLang `Arena::alloc`** (the live stdlib's
//! `Arena.ck` — a bump allocator over `Alloc::os_acquire`/`address_at`/
//! `load`/`store`, lowered through the whole pipeline like any user fn), and
//! the `ck_entry` wrapper installs the arena (`Arena::install()` — one `mmap`
//! plus two header stores) before the body runs — the `docs/lowering.md` §4
//! `Arena::alloc` seam, closed on the freestanding path.
//!
//! Asserts the FS "Done when" properties, matching `freestanding_write_run.rs`:
//! exact stdout bytes, exit 0, empty `NEEDED`, empty `nm -u`, no
//! libc/`ck_rt` symbols, low KB. Resolves against the **live** freestanding
//! stdlib (`tests/corpus/stdlib`, which now ships `Arena.ck`).
//!
//! Docker + host binutils (`readelf`, `nm`) are hard requirements, so this is
//! not `#[ignore]`d; a process-unique work dir plus a `Drop` guard keep it
//! parallel-safe and leak-free.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};

/// The exact bytes the runtime-built String holds: `"Hi, " + "ck"`.
const EXPECTED_STDOUT: &[u8] = b"Hi, ck";

/// A runtime `String` concat allocates through the CkLang `Arena.ck`, prints
/// the built bytes, exits 0, and the linked binary is freestanding (empty
/// NEEDED, no undefined symbols, no libc/`ck_rt` symbols, low KB).
#[test]
fn fn_main_concats_at_runtime_freestanding_and_exits_zero() {
    let name = unique_name("ck-freestanding-concat");
    let guard = Teardown::new(&name);
    let app = corpus_app("freestanding_concat");

    let (exit, stdout) = run_ck_capture(&name, &app);

    // (1) exact stdout bytes — the String was BUILT at runtime (two rodata
    // literals byte-copied into a fresh Arena.ck block), then written whole.
    assert_eq!(
        stdout.as_slice(),
        EXPECTED_STDOUT,
        "freestanding stdout should be exactly the concatenated bytes (got {:?})",
        String::from_utf8_lossy(&stdout)
    );
    // (2) exit 0 — the allocation fit the fixed region; no raise fired.
    assert_eq!(
        exit, 0,
        "the freestanding concat binary should compile, link, print, and exit 0"
    );

    // The linked binary lands in the container bind-mount, named after the app dir.
    let binary = ck_driver::run::work_dir_for(&name).join("freestanding_concat");
    assert!(
        binary.is_file(),
        "the linked freestanding binary should exist at {}",
        binary.display()
    );

    // (3) empty NEEDED — no dynamic dependency.
    let dynamic = readelf_d(&binary);
    assert!(
        !dynamic.contains("NEEDED"),
        "a freestanding static ELF must have no `NEEDED` entries; `readelf -d` was:\n{dynamic}"
    );

    // (4) no undefined symbols — every reference (incl. `ck_syscall`) is resolved.
    let undefined = nm_undefined(&binary);
    assert!(
        undefined.trim().is_empty(),
        "a freestanding binary must have no undefined symbols; `nm -u` was:\n{undefined}"
    );

    // (5) no libc / `ck_rt` symbols — `ck_rt_alloc` is genuinely gone from this
    // path: the allocator in this binary is the lowered CkLang `Arena.ck`.
    let symbols = nm_all(&binary);
    for forbidden in ["ck_rt", "printf", "malloc", "__libc"] {
        assert!(
            !symbols.contains(forbidden),
            "a freestanding binary must reference no `{forbidden}` symbol; `nm` contained it"
        );
    }
    // The concat path no longer routes through the arena cell: `"…" ++ "…"` is a
    // `Call(Concat::concat)` whose body allocates via `Alloc::os_acquire` (a
    // fresh mmap, off-arena), never touching the `ck_arena_cell` interim, until
    // FS7a dispatch-scoped allocation retargets it (debt, 2026-07-19). So the
    // cell is genuinely absent from this off-arena concat binary.
    assert!(
        !symbols.contains("ck_arena_cell"),
        "the off-arena concat path (os_acquire) must NOT carry the arena cell; `nm` was:\n{symbols}"
    );

    // (6) low KB — nothing like the ~2.1 MB libc floor (observed: 9 584 bytes).
    let size = std::fs::metadata(&binary).expect("binary metadata").len();
    assert!(
        size < 100 * 1024,
        "a freestanding concat binary should be low KB, was {size} bytes"
    );

    drop(guard);
}

// -- harness -----------------------------------------------------------------

/// `ckc --container <name> run <app> --stdlib <repo>/tests/corpus/stdlib`,
/// capturing stdout and returning `(exit_code, stdout_bytes)`. FS5 resolves
/// against the **live** freestanding stdlib (which ships `Arena.ck`), NOT the
/// deleted `stdlib_old` (FS8). `docker exec` forwards the
/// container program's stdout to this process, so the captured bytes are the
/// program's.
fn run_ck_capture(name: &str, app: &Path) -> (i32, Vec<u8>) {
    let stdlib = repo_root().join("tests").join("corpus").join("stdlib");
    let output = Command::new(ck_binary())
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
        .output()
        .expect("spawn the `ckc` binary");
    (
        output
            .status
            .code()
            .expect("`ck` exited with a status code"),
        output.stdout,
    )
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
