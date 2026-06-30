//! F3 gating goldens for the `compile → link → container → run` chain.
//!
//! Unlike F2's host-side codegen goldens, these stand up the real `ck`
//! container scaffold: each test invokes the built `ckc` binary as
//! `ck --container <name> run <file>.ck`, which compiles a real `.ck` source via
//! F1+F2, statically links it, drops it into the per-container bind-mount, and
//! `docker exec`s it inside Alpine. The asserts are the F3 contract: a zero exit
//! code propagated out of the container, the container actually running, the
//! binary visible in `/work` through the host side of the mount, and a second
//! `ck run` reusing the same container (identical container id, no second
//! `docker run`).
//!
//! Docker is a hard F3 requirement, so these are **not** `#[ignore]`d — they run
//! Docker for real. Parallel-safety: cargo runs tests concurrently, so each test
//! uses a process-unique container name (never the shared default `ck`) and tears
//! its containers down via a `Drop` guard that fires even on a panicking assert,
//! leaving no leaked containers.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};

use ck_driver::container::is_running;
use ck_driver::run::work_dir_for;

/// `fn main() -> Int { 0 }` runs in its own container; host sees exit 0, the
/// container is up, the binary is in `/work`, and a second run reuses it.
#[test]
fn hello_container() {
    let name = unique_name("ck-hello");
    let guard = Teardown::new(&[&name]);
    let src = write_source("mod Hello\n\nfn main() -> Int { 0 }\n");

    let exit = run_ck(&name, &src);
    assert_eq!(
        exit, 0,
        "hello program should exit 0 from inside the container"
    );
    assert!(
        is_running(&name).unwrap(),
        "container `{name}` should be running"
    );
    let binary = work_dir_for(&name).join("main");
    assert!(
        binary.is_file(),
        "binary should be visible in /work via the mount at {}",
        binary.display()
    );

    let id_before = container_id(&name);
    let exit_again = run_ck(&name, &src);
    assert_eq!(exit_again, 0, "second run should also exit 0");
    let id_after = container_id(&name);
    assert!(
        id_before.is_some(),
        "container should have an id after the first run"
    );
    assert_eq!(
        id_before, id_after,
        "second `ck run` must reuse the same container (no second `docker run`)"
    );

    drop(guard);
}

/// `ck --container experiment run main.ck` uses a named container instead of the
/// default; a second, differently-named run is fully independent (both up, with
/// distinct container ids).
#[test]
fn named_container() {
    let experiment = unique_name("ck-experiment");
    let other = unique_name("ck-other");
    let guard = Teardown::new(&[&experiment, &other]);
    let src = write_source("mod Main\n\nfn main() -> Int { 0 }\n");

    assert_eq!(run_ck(&experiment, &src), 0);
    assert_eq!(run_ck(&other, &src), 0);

    assert!(
        is_running(&experiment).unwrap(),
        "`{experiment}` should be running"
    );
    assert!(is_running(&other).unwrap(), "`{other}` should be running");
    let (a, b) = (container_id(&experiment), container_id(&other));
    assert!(a.is_some() && b.is_some(), "both containers should exist");
    assert_ne!(a, b, "the two named containers must be independent");

    drop(guard);
}

// -- harness -----------------------------------------------------------------

/// Removes its containers (`docker rm -f`) and work dirs on drop — so a
/// panicking assert above still leaves no leaked container behind.
struct Teardown {
    names: Vec<String>,
}

impl Teardown {
    fn new(names: &[&str]) -> Self {
        Self {
            names: names.iter().map(|n| (*n).to_owned()).collect(),
        }
    }
}

impl Drop for Teardown {
    fn drop(&mut self) {
        for name in &self.names {
            let _ = Command::new("docker").args(["rm", "-f", name]).output();
            let _ = std::fs::remove_dir_all(work_dir_for(name));
        }
    }
}

/// Invoke `ck --container <name> run <src>` and return its exit code.
fn run_ck(name: &str, src: &Path) -> i32 {
    let status = Command::new(ck_binary())
        .args(["--container", name, "run"])
        .arg(src)
        .status()
        .expect("spawn the `ckc` binary");
    status.code().expect("`ck` exited with a status code")
}

/// The running container's short id, or `None` if no such container is up.
fn container_id(name: &str) -> Option<String> {
    let out = Command::new("docker")
        .args([
            "ps",
            "--filter",
            &format!("name=^{name}$"),
            "--format",
            "{{.ID}}",
        ])
        .output()
        .expect("run docker ps");
    let id = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    (!id.is_empty()).then_some(id)
}

/// A process-unique container name, so concurrent tests never contend on one
/// container (the product's default `ck` is deliberately avoided here).
fn unique_name(prefix: &str) -> String {
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}-{}-{seq}", std::process::id())
}

/// Write `source` to a fresh per-call temp file named `main.ck` (its stem `main`
/// becomes the in-container binary name).
fn write_source(source: &str) -> PathBuf {
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("ck-f3-src-{}-{seq}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create source temp dir");
    let path = dir.join("main.ck");
    std::fs::write(&path, source).expect("write source file");
    path
}

/// Build (once) and locate the `ckc` binary plus its `libck_rt.a` floor library,
/// returning the binary's path. The staticlib is not a dependency of this test
/// binary, so the scheduler may not have emitted it; an explicit build of `ckc`
/// (which produces `ck`) and `ck_rt` guarantees both sit in the target dir.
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

/// Search the test executable's ancestor directories for a sibling file `name`
/// (the `target/<profile>/` dir holds both the test binary's parent and `ckc`).
fn find_near_exe(name: &str) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.ancestors()
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}
