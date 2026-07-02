//! The **LC10 raise → trap** gate (`lowering.md` §4;
//! `decisions-error-and-type-model.md` §0): a `Panic::raise` breaks the
//! running stack, runs the raising frame's registered `defer` **on the
//! propagation path**, and is intercepted by the explicit `trap` installed in
//! the calling stack, whose handler converts the raise to a value.
//!
//! `tests/corpus/raise_trap`: `risky` stores `7`, registers a defer that
//! stores `42`, then raises `BoomErr::Oops`. The defer runs during
//! propagation (7 → 42); the caller's `trap(e: BoomErr)` fires and its
//! handler reads the cell back — so **exit 42** proves, in one number, that
//! (a) the raise left `risky` non-locally, (b) the defer ran on the raise
//! path, and (c) the trap dispatched by error type and resolved the raise
//! (execution resumed at the end of the trap's lexical scope). Exit 7 would
//! mean the defer was skipped; exit 0 that the raise never propagated; exit
//! 101 that the trap never fired (the raise reached the boundary).
//!
//! The whole mechanism is the lowering pass's error-return transform over the
//! raise cell — no unwind tables, no runtime — so the binary stays
//! freestanding and the FS no-libc properties are asserted too.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};

/// The value `risky`'s defer stored on the raise path, read by the handler.
const EXPECTED_EXIT: i32 = 42;

/// A raise runs the defer on its way out and lands in the caller's `trap`.
#[test]
fn a_raise_runs_the_defer_and_is_trapped_by_type() {
    let name = unique_name("ck-raise-trap");
    let guard = Teardown::new(&name);
    let app = corpus_app("raise_trap");

    let exit = run_ck(&name, &app);
    assert_eq!(
        exit, EXPECTED_EXIT,
        "the trap handler reads the defer's store back: {EXPECTED_EXIT}; \
         7 means the defer was skipped on the raise path, 0 means the raise \
         never propagated, 101 means the trap never fired"
    );

    let binary = ck_driver::run::work_dir_for(&name).join("raise_trap");
    assert!(binary.is_file(), "freestanding binary missing");
    let dynamic = readelf_d(&binary);
    assert!(
        !dynamic.contains("NEEDED"),
        "freestanding ELF must have no `NEEDED`; readelf -d:\n{dynamic}"
    );
    let undefined = nm_undefined(&binary);
    assert!(
        undefined.trim().is_empty(),
        "freestanding binary must have no undefined symbols; nm -u:\n{undefined}"
    );
    let symbols = nm_all(&binary);
    for forbidden in ["ck_rt", "printf", "malloc", "__libc"] {
        assert!(
            !symbols.contains(forbidden),
            "freestanding binary must not reference `{forbidden}`"
        );
    }
    let size = std::fs::metadata(&binary).expect("binary metadata").len();
    assert!(size < 100 * 1024, "should be low KB, was {size} bytes");

    drop(guard);
}

// -- harness (the freestanding-gate shape, `freestanding_mem_run.rs`) --------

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

fn readelf_d(binary: &Path) -> String {
    let out = Command::new("readelf")
        .arg("-d")
        .arg(binary)
        .output()
        .expect("spawn `readelf`");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn nm_undefined(binary: &Path) -> String {
    let out = Command::new("nm")
        .arg("-u")
        .arg(binary)
        .output()
        .expect("spawn `nm -u`");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn nm_all(binary: &Path) -> String {
    let out = Command::new("nm").arg(binary).output().expect("spawn `nm`");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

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

fn unique_name(prefix: &str) -> String {
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}-{}-{seq}", std::process::id())
}

fn corpus_app(name: &str) -> PathBuf {
    repo_root().join("tests").join("corpus").join(name)
}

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

fn find_near_exe(name: &str) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.ancestors()
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}
