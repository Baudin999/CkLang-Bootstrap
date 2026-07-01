//! The **FS3** gate (`stdlib.md` §8, Phase FS-2, the payoff): a `fn main` that
//! calls `Log::info("Hello, world")` prints those exact bytes to stdout through a
//! **real CkLang `Log` provider** — freestanding, no libc — and exits 0.
//!
//! Where `freestanding_write_run.rs` proves a *direct* `Sys::write` syscall (FS2),
//! this proves the whole dispatch chain runs freestanding: `Log::info` dispatches
//! to its sole provider `StdoutLog::info`, whose body is real CkLang
//! (`Sys::write(1, msg)`) bottoming out in one `write`(1) syscall the compiler
//! emits via the hand-asm trampoline. Dispatch, user-fn emission (of the
//! provider), and the syscall leaf are the SAME code path the libc `fn main`
//! uses; only the `ck_entry` wrapper + the `-nostdlib` link differ (the FS3 thin
//! fork). It resolves against the **live** freestanding stdlib
//! (`tests/corpus/stdlib`, which now ships the CkLang `StdoutLog.ck` +
//! `Log.ck`/`Log.ckh` + `Sys.ck`/`Sys.ckh`).
//!
//! The assertions are the doc's "Done when":
//!   1. captured container stdout is exactly `Hello, world`;
//!   2. exit 0 in the container (`docker exec`);
//!   3. empty `NEEDED` (`readelf -d`) — no dynamic dependency;
//!   4. no undefined symbols (`nm -u` empty);
//!   5. no libc / `ck_rt` symbols (`nm` has no `ck_rt_*` / `printf` / `malloc` /
//!      `__libc_*`);
//!   6. low KB (not the ~2.1 MB libc floor).
//!
//! Docker + host binutils (`readelf`, `nm`) are hard requirements, so this is not
//! `#[ignore]`d; a process-unique container name plus a `Drop` guard keep it
//! parallel-safe and leak-free.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};

/// The exact bytes `freestanding_log`'s `fn main` writes: `Log::info("Hello,
/// world")` → `StdoutLog::info` → `Sys::write(1, "Hello, world")` — the raw
/// message, no level prefix (FS3 writes the raw message; the formatted `[INFO] `
/// prefix needs `String::concat`, out of this cascade).
const EXPECTED_STDOUT: &[u8] = b"Hello, world";

/// `Log::info(<literal>)` prints exactly the literal's bytes to stdout through the
/// real CkLang `StdoutLog` provider's `write`(1) syscall, exits 0, and the linked
/// binary is freestanding (empty NEEDED, no undefined symbols, no libc/`ck_rt`
/// symbols, low KB).
#[test]
fn fn_main_logs_via_cklang_provider_freestanding_and_exits_zero() {
    let name = unique_name("ck-freestanding-log");
    let guard = Teardown::new(&name);
    let app = corpus_app("freestanding_log");

    let (exit, stdout) = run_ck_capture(&name, &app);

    // (1) exact stdout bytes — flows source literal → dispatch → provider → syscall.
    assert_eq!(
        stdout.as_slice(),
        EXPECTED_STDOUT,
        "freestanding stdout should be exactly the logged message (got {:?})",
        String::from_utf8_lossy(&stdout)
    );
    // (2) exit 0.
    assert_eq!(
        exit, 0,
        "the freestanding log binary should compile, link, print, and exit 0"
    );

    // The linked binary lands in the container bind-mount, named after the app dir.
    let binary = ck_driver::run::work_dir_for(&name).join("freestanding_log");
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

    // (5) no libc / `ck_rt` symbols — the binary references no external floor.
    let symbols = nm_all(&binary);
    for forbidden in ["ck_rt", "printf", "malloc", "__libc"] {
        assert!(
            !symbols.contains(forbidden),
            "a freestanding binary must reference no `{forbidden}` symbol; `nm` contained it"
        );
    }

    // (6) low KB — nothing like the ~2.1 MB libc floor.
    let size = std::fs::metadata(&binary).expect("binary metadata").len();
    assert!(
        size < 100 * 1024,
        "a freestanding log binary should be low KB, was {size} bytes"
    );

    drop(guard);
}

// -- harness -----------------------------------------------------------------

/// `ckc --container <name> run <app> --stdlib <repo>/tests/corpus/stdlib`,
/// capturing stdout and returning `(exit_code, stdout_bytes)`. FS3 resolves
/// against the **live** freestanding stdlib (which ships the CkLang `StdoutLog` +
/// `Log` + `Sys`), NOT the transitional `stdlib_old` the libc paths use.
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
            .args(["build", "-p", "ckc", "-p", "ck_rt"])
            .current_dir(&workspace)
            .status()
            .is_ok_and(|s| s.success());
        assert!(ok, "failed to build the `ckc` binary and floor library");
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
