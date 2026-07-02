//! The **LC10 `defer`** gate (`lowering.md` §4): defers run at the NORMAL
//! scope exit, after the body, in **reverse registration order** — proven by
//! an exit code only reverse-order execution can produce.
//!
//! `tests/corpus/defer_runs` stores `1` into an mmapped cell, then exits its
//! frame through two registered defers: the later-registered one adds 20, the
//! earlier-registered one doubles. Reverse order is `(1 + 20) * 2 = 42`;
//! registration order would be `(1 * 2) + 20 = 22`; skipping them would leave
//! `1`. **Exit 42** therefore proves both halves of the `defer` contract.
//!
//! The binary is freestanding (the defer machinery is a pure lowering-pass
//! desugaring — no runtime support), so the FS no-libc properties are
//! asserted too: empty `NEEDED`, empty `nm -u`, no libc/`ck_rt` symbols.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};

/// `(1 + 20) * 2` — reverse-order defer execution.
const EXPECTED_EXIT: i32 = 42;

/// The two defers run at the normal exit, newest-first; the freestanding
/// binary carries no floor.
#[test]
fn defers_run_in_reverse_order_at_the_normal_exit() {
    let name = unique_name("ck-defer-runs");
    let guard = Teardown::new(&name);
    let app = corpus_app("defer_runs");

    let exit = run_ck(&name, &app);
    assert_eq!(
        exit, EXPECTED_EXIT,
        "reverse-order defers compute (1 + 20) * 2 = {EXPECTED_EXIT}; \
         22 means registration order, 1 means the defers never ran"
    );

    let binary = ck_driver::run::work_dir_for(&name).join("defer_runs");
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
