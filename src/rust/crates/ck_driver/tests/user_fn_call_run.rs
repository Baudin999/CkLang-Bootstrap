//! The **user function application** golden (slice S1): `ckc run <dir>` on an
//! `actor Main` whose `spawn` body calls a user-defined `fn` that takes a
//! parameter and uses it. The callee prints through the `Log` interface, so this
//! proves the whole S1 vertical end-to-end: the driver discovers the transitive
//! user callee (`emit`), lowers it to its own Cranelift function with a real
//! `String` parameter, binds that parameter to the entry block's `(ptr, len)`
//! pair, and the call site (`emit("world")`) threads the literal argument through
//! — printing `world` between the `Main`-spawned and `Main`-despawned events.
//!
//! The sibling `actor_behavior_run.rs` proves a `spawn` body that calls an
//! intrinsic leaf directly; this proves it can call *through a user function*
//! first. The parameterized fn is deliberate: a 0-parameter function is just the
//! `n = 0` case of the one uniform mechanism, so the fixture exercises the
//! general path (`n = 1`, a `String`) to prove it.
//!
//! Docker is a hard requirement (the program runs inside the `ckc` container), so
//! this is not `#[ignore]`d; a process-unique container name plus a `Drop` guard
//! keep it parallel-safe and leak-free — the same harness `actor_behavior_run.rs`
//! uses.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use ck_rt::{DespawnReason, MetaEvent};

use ck_driver::meta::{META_STREAM_FILE, StreamReader};
use ck_driver::run::work_dir_for;

/// An entry actor whose `spawn` body calls a user function `emit(name)` that
/// prints its `String` parameter through the `Log` interface op (`Log::info`),
/// bound to the sole stdlib provider (`StdoutLog`) by compile-time DI.
const SOURCE: &str = "\
mod Main

fn emit(name: String) -> Unit effect Log {
  Log::info(name)
}

actor Main {
  spawn() -> Unit effect Log {
    emit(\"world\")
  }
  test {}
}
";

/// The `spawn` body calls `emit(\"world\")`, `emit` uses its parameter, and the
/// result is the exact bytes `world` on stdout with the three-event `Main`
/// lifecycle framing it.
#[test]
fn spawn_calls_user_fn_with_parameter_and_prints() {
    let name = unique_name("ck-user-fn-call");
    let guard = Teardown::new(&name);
    let project = write_project(SOURCE);

    let (exit, stdout) = run_ck_capture(&name, &project);
    assert_eq!(
        exit,
        0,
        "the actor binary should compile, run its spawn body's user-fn call, and exit 0 (stdout: {:?})",
        String::from_utf8_lossy(&stdout)
    );

    // The parameter flowed through the user-fn call to the Log leaf.
    assert_eq!(
        stdout.as_slice(),
        b"world",
        "stdout should be exactly the argument passed through the user function, no trailing newline"
    );

    // ...and the lifecycle still framed it: spawn ... behavior ... despawn.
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
    assert_eq!(kind, "RootSupervisor", "event 0 is the root supervisor");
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
    assert_eq!(kind, "Main", "event 1 is the declared actor `Main`");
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
/// decoded, or a generous deadline elapses.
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

// -- harness (mirrors actor_behavior_run.rs) ---------------------------------

/// `ckc --container <name> run <dir> --stdlib <repo stdlib>`, capturing stdout and
/// returning `(exit_code, stdout_bytes)`.
fn run_ck_capture(name: &str, dir: &Path) -> (i32, Vec<u8>) {
    let stdlib = repo_root().join("tests").join("corpus").join("stdlib_old");
    let output = Command::new(ck_binary())
        .args([
            "--container",
            ck_driver::container::TEST_CONTAINER,
            "--work",
            name,
            "run",
        ])
        .arg(dir)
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

/// Removes this run's work subdir on drop (the shared container persists).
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

/// A process-unique container name so concurrent tests never contend.
fn unique_name(prefix: &str) -> String {
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}-{}-{seq}", std::process::id())
}

/// Write a single `Main.ck` into a fresh per-call temp project directory and
/// return that directory.
fn write_project(source: &str) -> PathBuf {
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("ck-user-fn-call-{}-{seq}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create project temp dir");
    std::fs::write(dir.join("Main.ck"), source).expect("write Main.ck");
    dir
}

/// The repo root, four parents above this crate's manifest dir.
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

/// Build (once) and locate the `ckc` binary plus its `libck_rt.a` floor library.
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
