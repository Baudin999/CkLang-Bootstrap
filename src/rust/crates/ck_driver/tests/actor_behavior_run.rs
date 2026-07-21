//! The **actor behavior execution** golden: `ck run <dir>` on an `actor Main`
//! whose `spawn` body prints runs that body *between* the `Main`-spawned and
//! `Main`-despawned lifecycle events — so the program both emits the lifecycle on
//! the meta stream AND writes the line to stdout from inside the container.
//!
//! The sibling `closure_run.rs` proves the actor lifecycle with an **empty**
//! `spawn` (no output); `stdout_run.rs` / `log_interface_run.rs` prove a `fn main`
//! body prints. This proves the actor's `spawn` body itself runs as compiled
//! code: the synthesized `main` lowers the body into a separate `ck_actor_behavior`
//! function and passes its address to `ck_rt_run_actor`, which calls it after the
//! two `ActorSpawned` events and before the `ActorDespawned` — so the
//! `StdoutLog::info` / `Log::info` write lands during the actor's life.
//!
//! Two cases prove both call shapes work inside an actor body, mirroring the
//! `fn main` pair: a **concrete** provider call (`StdoutLog::info`, resolved to
//! `Resolution::Item(Fn)`) and an **interface** call (`Log::info`, resolved to
//! `Resolution::Op` and bound to the sole provider `StdoutLog` by compile-time
//! DI). Each asserts the three-event `Main` lifecycle on the meta stream AND the
//! exact stdout bytes. Docker is a hard requirement, so these are not `#[ignore]`d;
//! a process-unique container name plus a `Drop` guard keep them parallel-safe and
//! leak-free.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use ck_wire::{DespawnReason, MetaEvent};

use ck_driver::meta::{META_STREAM_FILE, StreamReader};
use ck_driver::run::work_dir_for;

/// An entry actor whose `spawn` body prints `text` through the **concrete**
/// `StdoutLog` provider — a direct provider call (`Resolution::Item(Fn)`), no
/// `Log`-interface dispatch. The `::String` coercion (letter-led, §1b) meets
/// `info`'s `msg: String` (= `String<64>`) param at the strict `fn` boundary
/// (values V4: a string literal buckets to a tight `String<N>`, and §1a coerces
/// nothing implicitly — the direct fn call is strict-checked, the interface op
/// is not). `String` is bare because the alias carries its bound.
fn concrete_src(text: &str) -> String {
    format!(
        "mod Main\n\nactor Main {{\n  fn spawn() -> Unit {{\n    StdoutLog::info(\"{text}\"::String)\n  }}\n  test {{}}\n}}\n"
    )
}

/// An entry actor whose `spawn` body prints `text` through the **`Log` interface**
/// op (`Log::info`, `Resolution::Op`), bound to the sole stdlib provider
/// (`StdoutLog`) by compile-time sole-impl dispatch — no concrete provider named.
fn interface_src(text: &str) -> String {
    format!(
        "mod Main\n\nactor Main {{\n  fn spawn() -> Unit effect Log {{\n    Log::info(\"{text}\")\n  }}\n  test {{}}\n}}\n"
    )
}

/// A concrete-provider `spawn` body prints exactly its literal's bytes to stdout
/// *and* runs the `Main` lifecycle — the body executes between spawn and despawn.
#[test]
fn concrete_provider_spawn_body_runs_and_prints() {
    assert_behaves(
        "ck-actor-concrete",
        &concrete_src("behavior ran"),
        b"behavior ran",
    );
}

/// An interface-op `spawn` body (`Log::info`) dispatches to `StdoutLog` and prints
/// — proving compile-time DI works in an actor body, not just a `fn main`.
#[test]
fn interface_spawn_body_dispatches_and_prints() {
    assert_behaves(
        "ck-actor-iface",
        &interface_src("via interface"),
        b"via interface",
    );
}

/// Compile + run an app whose `Main.spawn` prints `expected`, asserting a clean
/// exit, the three-event `Main` lifecycle on the meta stream, and stdout equal to
/// `expected` (no trailing newline — the floor leaf appends none).
fn assert_behaves(prefix: &str, source: &str, expected: &[u8]) {
    let name = unique_name(prefix);
    let guard = Teardown::new(&name);
    let project = write_project(source);

    let (exit, stdout) = run_ck_capture(&name, &project);
    assert_eq!(
        exit,
        0,
        "the actor binary should compile, run its spawn body, and exit 0 (stdout: {:?})",
        String::from_utf8_lossy(&stdout)
    );

    // The spawn body's effect reached stdout — the body ran.
    assert_eq!(
        stdout.as_slice(),
        expected,
        "stdout should be exactly the spawn body's literal bytes with no trailing newline"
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

/// `ck --container <name> run <dir> --stdlib <repo stdlib>`, capturing stdout and
/// returning `(exit_code, stdout_bytes)`. `docker exec` forwards the container
/// program's stdout to this process, so the captured bytes are the program's.
fn run_ck_capture(name: &str, dir: &Path) -> (i32, Vec<u8>) {
    let stdlib = repo_root().join("tests").join("corpus").join("stdlib");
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
    let dir = std::env::temp_dir().join(format!("ck-actor-behavior-{}-{seq}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create project temp dir");
    std::fs::write(dir.join("Main.ck"), source).expect("write Main.ck");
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
