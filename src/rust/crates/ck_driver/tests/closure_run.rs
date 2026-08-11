//! Order-5a gating golden, **closure-routed**: `ck run <dir>` compiles a
//! multi-module project (app + injected stdlib) and runs its entry actor's
//! lifecycle in the container.
//!
//! The sibling `actor_lifecycle.rs` proves the single-*file* actor path; this
//! proves the *directory* path. `ck --container <name> run <dir> --stdlib <std>`
//! loads `<dir>` as a project closure through `ck_load::load_project` + the
//! cross-module front-end (so a stdlib effect like `Log` resolves), finds the
//! app's `actor`, emits it via the same order-5a `emit_actor_object` entry,
//! links it, and `docker exec`s it inside Alpine. The spawn **body is not
//! executed** this slice (behavior execution + effect dispatch + the native
//! leaf are later slices), so there is no program output — only the boot
//! supervisor + actor lifecycle reach the meta stream, which the host reads
//! back through the bind-mount.
//!
//! Docker is a hard runtime requirement, so these are **not** `#[ignore]`d. A
//! process-unique container name plus a `Drop` guard (`docker rm -f`) keep them
//! parallel-safe and leak-free even on a panicking assert.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use ck_wire::{DespawnReason, MetaEvent};

use ck_driver::meta::{META_STREAM_FILE, StreamReader};
use ck_driver::run::work_dir_for;

/// A trivial entry actor — the `noop` corpus shape: no state, no effects, an
/// empty `spawn` body and the mandatory empty `test`.
const MAIN_SRC: &str = "mod Main\n\nactor Main {\n  fn spawn() {}\n  test {}\n}\n";

/// A second app module the closure must load alongside `Main` — proves the run
/// path resolves a *multi-module* project, not one file in isolation. A lone
/// impl with one private fn: legal, clean, no header needed.
const HELPER_SRC: &str = "mod Helper\n\nfn help() -> Int { 0 }\n";

/// A 2-module temp project — `Main.ck` (the entry actor) plus a sibling
/// `Helper.ck` — compiled through the closure: the boot supervisor spawns
/// `Main` under it and despawns it `Normal`, three lifecycle events in order
/// with the parent linkage intact. The presence of `Helper` proves the closure
/// loaded more than one module before finding the app's entry actor.
#[test]
fn closure_actor_lifecycle() {
    let name = unique_name("ck-closure");
    let guard = Teardown::new(&name);
    let project = write_project(&[("Main.ck", MAIN_SRC), ("Helper.ck", HELPER_SRC)]);

    let exit = run_ck_dir(&name, &project);
    assert_eq!(
        exit, 0,
        "the closure-compiled actor binary should boot, run the lifecycle, and exit 0"
    );

    let events = read_lifecycle(&work_dir_for(&name).join(META_STREAM_FILE));
    assert_main_lifecycle(&events);
    drop(guard);
}

/// `ck run tests/corpus_test_run/helloWorld --stdlib tests/corpus/stdlib` compiles
/// through the closure: `Log` resolves via the injected stdlib (the front-end
/// is clean), and `Main` runs its lifecycle. No stdout is asserted — the spawn
/// body (`Log::info("hello, world")`) is not executed this slice; the
/// "hello, world" line lands when behavior execution + effect dispatch + the
/// native leaf land. Until then this proves helloWorld *compiles through the
/// closure* and runs the entry actor's lifecycle.
#[test]
fn hello_world_runs_main_lifecycle_through_the_closure() {
    let name = unique_name("ck-hello");
    let guard = Teardown::new(&name);
    let app = repo_root()
        .join("tests")
        .join("corpus_test_run")
        .join("helloWorld");
    let stdlib = repo_root().join("tests").join("corpus").join("stdlib");

    let exit = run_ck_dir_with_stdlib(&name, &app, &stdlib);
    assert_eq!(
        exit, 0,
        "helloWorld should compile through the closure and run its `Main` lifecycle"
    );

    let events = read_lifecycle(&work_dir_for(&name).join(META_STREAM_FILE));
    assert_main_lifecycle(&events);
    drop(guard);
}

/// Regression: a **relative** app path must work — `ck run tests/corpus_test_run/helloWorld`
/// (or, from `src/rust`, `../../tests/corpus_test_run/helloWorld`) is the normal user
/// invocation, not an absolute std-temp path. The loader stores each module
/// under a lexically-normalized root while the closure cascade filters app-owned
/// files by `starts_with(app_root)`; without canonicalizing the run boundary the
/// two disagree and *no entry actor is found* (the bug this guards). Runs the
/// exact `..`-relative repro from `src/rust` and asserts the `Main` lifecycle.
#[test]
fn closure_run_accepts_a_relative_app_path() {
    let name = unique_name("ck-relative");
    let guard = Teardown::new(&name);
    let cwd = repo_root().join("src").join("rust");

    let exit = run_ck_dir_in(
        &name,
        &cwd,
        Path::new("../../tests/corpus_test_run/helloWorld"),
        Path::new("../../tests/corpus/stdlib"),
    );
    assert_eq!(
        exit, 0,
        "a relative (`..`-containing) app path should resolve and run the `Main` lifecycle"
    );

    let events = read_lifecycle(&work_dir_for(&name).join(META_STREAM_FILE));
    assert_main_lifecycle(&events);
    drop(guard);
}

/// Assert the three order-5a lifecycle events: root supervisor (no parent) →
/// `Main` spawned under it → `Main` despawned `Normal`.
fn assert_main_lifecycle(events: &[MetaEvent]) {
    assert_eq!(
        events.len(),
        5,
        "three lifecycle events plus the two arena observations \
         (ArenaHighWater, ArenaReclaimed) at despawn = five, got {events:?}"
    );

    let MetaEvent::ActorSpawned {
        actor: root,
        kind,
        parent,
    } = &events[0]
    else {
        panic!("event 0 must be ActorSpawned, got {:?}", events[0]);
    };
    assert_eq!(kind, "", "root kind ships empty (declared FS7b residue)");
    assert_eq!(*parent, None, "the root supervisor has no parent");
    let root = *root;

    let MetaEvent::ActorSpawned {
        actor: child,
        kind,
        parent,
    } = &events[1]
    else {
        panic!("event 1 must be ActorSpawned, got {:?}", events[1]);
    };
    assert_eq!(kind, "", "actor kind ships empty (declared FS7b residue)");
    assert_eq!(
        *parent,
        Some(root),
        "Main is parented to the root supervisor"
    );
    let child = *child;
    assert_ne!(child, root, "Main has a distinct id from the root");

    let MetaEvent::ActorDespawned { actor, reason } = &events[2] else {
        panic!("event 2 must be ActorDespawned, got {:?}", events[2]);
    };
    assert_eq!(
        *actor, child,
        "the actor that spawned is the one that despawns"
    );
    assert_eq!(*reason, DespawnReason::Normal, "a clean run-to-completion");

    // The two arena observations at despawn (slice M-start): the child's arena
    // peak is reported, then the arena is reclaimed wholesale — the
    // no-leak-across-a-spawn/death-cycle invariant.
    let MetaEvent::ArenaHighWater { actor, .. } = &events[3] else {
        panic!("event 3 must be ArenaHighWater, got {:?}", events[3]);
    };
    assert_eq!(*actor, child, "the high-water is the child's arena");
    let MetaEvent::ArenaReclaimed { actor } = &events[4] else {
        panic!("event 4 must be ArenaReclaimed, got {:?}", events[4]);
    };
    assert_eq!(*actor, child, "the child's arena was reclaimed on despawn");
}

/// Poll the host side of the bind-mount until all three lifecycle records have
/// decoded, or a generous deadline elapses (returning whatever streamed so the
/// caller's `len` assert fails honestly).
fn read_lifecycle(path: &Path) -> Vec<MetaEvent> {
    let mut reader = StreamReader::new(path);
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut events = Vec::new();
    loop {
        events.extend(reader.poll());
        if events.len() >= 5 || Instant::now() >= deadline {
            return events;
        }
        thread::sleep(Duration::from_millis(20));
    }
}

// -- harness -----------------------------------------------------------------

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
        let _ = std::fs::remove_dir_all(work_dir_for(&self.name));
    }
}

/// `ck --container <name> run <dir> --stdlib <repo stdlib>`, returning the exit
/// code. Uses the repo's bootstrap stdlib so the run is location-independent.
fn run_ck_dir(name: &str, dir: &Path) -> i32 {
    let stdlib = repo_root().join("tests").join("corpus").join("stdlib");
    run_ck_dir_with_stdlib(name, dir, &stdlib)
}

/// `ck --container <name> run <dir> --stdlib <stdlib>`, returning the exit code.
fn run_ck_dir_with_stdlib(name: &str, dir: &Path, stdlib: &Path) -> i32 {
    run_ck_dir_in(name, &std::env::current_dir().expect("cwd"), dir, stdlib)
}

/// `ck --container <name> run <dir> --stdlib <stdlib>` with the process **cwd**
/// set to `cwd`, returning the exit code. Lets a fixture pass `dir`/`stdlib` as
/// paths relative to `cwd` (incl. `..`), exercising the run boundary's path
/// canonicalization the way a real shell invocation does.
fn run_ck_dir_in(name: &str, cwd: &Path, dir: &Path, stdlib: &Path) -> i32 {
    let status = Command::new(ck_binary())
        .current_dir(cwd)
        .args([
            "--container",
            ck_driver::container::TEST_CONTAINER,
            "--work",
            name,
            "run",
        ])
        .arg(dir)
        .arg("--stdlib")
        .arg(stdlib)
        .status()
        .expect("spawn the `ckc` binary");
    status.code().expect("`ck` exited with a status code")
}

/// A process-unique container name so concurrent tests never contend.
fn unique_name(prefix: &str) -> String {
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}-{}-{seq}", std::process::id())
}

/// Write `files` (name → source) into a fresh per-call temp project directory
/// (its name is the binary stem) and return that directory.
fn write_project(files: &[(&str, &str)]) -> PathBuf {
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("ck-closure-{}-{seq}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create project temp dir");
    for (file_name, source) in files {
        std::fs::write(dir.join(file_name), source).expect("write project file");
    }
    dir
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

/// Build (once) and locate the `ckc` binary plus its `libck_rt.a` floor library,
/// returning the binary's path. The staticlib is not a dependency of this test
/// binary, so an explicit build of `ckc` (which produces `ck`) and `ck_rt`
/// guarantees both sit in the target dir next to the test executable.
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
