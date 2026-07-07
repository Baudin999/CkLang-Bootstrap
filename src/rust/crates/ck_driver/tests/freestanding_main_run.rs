//! The **FS1** gate: the pinned bare `fn main() -> Unit {}` (`docs/stdlib.md` §7)
//! links to a **freestanding** static ELF — no libc, no Rust std, no `ck_rt` —
//! that exits 0 in the Alpine container.
//!
//! Where `stdout_run.rs` proves the *libc* `fn main` path prints, this proves the
//! freestanding `fn main` path is genuinely free of any external floor. The
//! `freestanding_main` corpus app (`mod main` / `fn main() -> Unit {}`) compiles
//! via the closure run path, whose empty-body `fn main` is emitted as a single
//! `ck_entry` returning 0 and linked `cc -nostdlib -static -no-pie <obj>
//! ck_start.o` (the hand-asm crt `crt/ck_start.s`: `_start` + `ck_syscall`).
//!
//! The assertions are the doc's "Done when" (`docs/stdlib.md` §8, FS1 row):
//!   1. exit 0 in the container (`docker exec`);
//!   2. empty `NEEDED` (`readelf -d`) — no dynamic dependency;
//!   3. no undefined symbols (`nm -u` empty) — catches any Cranelift-synthesized
//!      libcall per `docs/stdlib.md` §4.6 that slipped through unlinked;
//!   4. no libc / `ck_rt` symbols (`nm` has no `ck_rt_*` / `printf` / `malloc` /
//!      `__libc_*`);
//!   5. single-digit → low KB (not the ~2.1 MB libc floor).
//!
//! Plus the run-reporter UX contract for meta-less binaries (2026-07-05): a bare
//! `fn main` emits no meta stream, so `ckc run` prints the clearly-marked
//! `app execution (exec-timed):` ESTIMATE (round-trip minus the docker-exec
//! baseline) and never the unqualified meta-derived `app execution:` line (6).
//!
//! Docker + host binutils (`readelf`, `nm`) are hard requirements, so this is not
//! `#[ignore]`d; a process-unique container name plus a `Drop` guard keep it
//! parallel-safe and leak-free.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};

/// The bare `fn main() -> Unit {}` corpus app links freestanding and exits 0, and
/// the linked binary carries no external floor (empty NEEDED, no undefined
/// symbols, no libc/`ck_rt` symbols) and is low KB.
#[test]
fn empty_fn_main_links_freestanding_and_exits_zero() {
    let name = unique_name("ck-freestanding");
    let guard = Teardown::new(&name);
    let app = corpus_app("freestanding_main");

    let (exit, stderr) = run_ck(&name, &app);
    assert_eq!(
        exit, 0,
        "the freestanding `fn main` binary should compile, link, run, and exit 0"
    );

    // (6) the run narration reports an execution time even though a bare
    // `fn main` emits no meta stream: the exec-timed ESTIMATE (round-trip minus
    // the measured docker-exec baseline), always carrying the `(exec-timed)`
    // marker — and never the unqualified meta-derived `app execution:` line,
    // which the meta stream alone may produce.
    assert!(
        stderr.contains("app execution (exec-timed): "),
        "a fn-main app reports the marked exec-timed estimate; stderr was:\n{stderr}"
    );
    assert!(
        !stderr.contains("app execution: "),
        "no meta stream ⇒ the unqualified meta-derived line must not appear; stderr was:\n{stderr}"
    );

    // The linked binary lands in the container bind-mount, named after the app dir.
    let binary = ck_driver::run::work_dir_for(&name).join("freestanding_main");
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

    // (3) no undefined symbols — every reference is resolved in the binary.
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
        "a freestanding no-op binary should be low KB, was {size} bytes"
    );

    drop(guard);
}

// -- harness -----------------------------------------------------------------

/// `ckc --container <name> run <app> --stdlib <repo stdlib>`, returning the
/// exit code and the captured stderr narration. The empty `fn main` produces no
/// stdout; the exit code, the linked binary (inspected by the caller), and the
/// stderr run report matter here.
fn run_ck(name: &str, app: &Path) -> (i32, String) {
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
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// `readelf -d <binary>` output (the dynamic section; empty NEEDED is the FS1
/// property). Requires host binutils.
fn readelf_d(binary: &Path) -> String {
    let out = Command::new("readelf")
        .arg("-d")
        .arg(binary)
        .output()
        .expect("spawn `readelf`");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// `nm -u <binary>` output (undefined symbols; empty is the FS1 property).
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
