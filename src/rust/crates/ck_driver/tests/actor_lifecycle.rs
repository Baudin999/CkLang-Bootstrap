//! Order-5a gating golden: a compiled `actor Main` runs its lifecycle in the
//! container and the host streams the lifecycle events back.
//!
//! Mirrors `execution.rs`: it invokes the real `ckc` binary as
//! `ckc --container <name> run <project dir>`, which compiles the actor
//! project (app + injected live stdlib — since FS8 an actor's lifecycle is the
//! lowered CkLang `Supervisor.ck`, so it needs the closure) into a
//! freestanding binary, links it `-nostdlib -static`, drops it in the
//! per-container bind-mount, and `docker exec`s it inside Alpine. The CkLang
//! supervisor spawns the actor, runs its (empty) behavior, despawns it, and
//! emits the 5-event lifecycle through `Meta.ck`; the host reads the stream
//! back through the mount and asserts the identities, the parent linkage, and
//! the order.
//!
//! Docker is a hard runtime requirement, so this is **not** `#[ignore]`d. A
//! process-unique container name plus a `Drop` guard (`docker rm -f`) keep it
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

/// The smallest actor that resolves clean single-file — the `noop` corpus shape:
/// no state, no effects, an empty `spawn` body and the mandatory empty `test`.
const ACTOR_SRC: &str = "mod Main\n\nactor Main {\n  fn spawn() {}\n  test {}\n}\n";

/// `ck run` on `actor Main { fn spawn() {} test {} }` boots the root supervisor,
/// spawns `Main` under it, and despawns it `Normal` — three lifecycle events on
/// the meta stream, in order, with the parent linkage intact.
#[test]
fn actor_lifecycle() {
    let name = unique_name("ck-actor");
    let guard = Teardown::new(&name);
    let src = write_project(ACTOR_SRC);

    let exit = run_ck(&name, &src);
    assert_eq!(
        exit, 0,
        "the actor binary should boot, run the lifecycle, and exit 0"
    );

    let meta_path = work_dir_for(&name).join(META_STREAM_FILE);
    let events = read_lifecycle(&meta_path);
    assert_eq!(
        events.len(),
        5,
        "three lifecycle events plus the two arena observations \
         (ArenaHighWater, ArenaReclaimed) at despawn = five, got {events:?}"
    );

    // 1. The universal root supervisor, no parent.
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

    // 2. `Main` spawned as a child of the root.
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

    // 3. `Main` leaves cleanly; its arena is reclaimed.
    let MetaEvent::ActorDespawned { actor, reason } = &events[2] else {
        panic!("event 2 must be ActorDespawned, got {:?}", events[2]);
    };
    assert_eq!(
        *actor, child,
        "the actor that spawned is the one that despawns"
    );
    assert_eq!(*reason, DespawnReason::Normal, "a clean run-to-completion");

    // 4. The arena's peak is reported — this empty-spawn actor allocates nothing,
    //    so its high-water is honestly zero — and 5. the arena is reclaimed on
    //    despawn (the no-leak-across-a-spawn/death-cycle invariant, slice M-start).
    let MetaEvent::ArenaHighWater { actor, bytes } = &events[3] else {
        panic!("event 3 must be ArenaHighWater, got {:?}", events[3]);
    };
    assert_eq!(*actor, child, "the high-water is the child's arena");
    assert_eq!(*bytes, 0, "an empty spawn body allocates nothing");
    let MetaEvent::ArenaReclaimed { actor } = &events[4] else {
        panic!("event 4 must be ArenaReclaimed, got {:?}", events[4]);
    };
    assert_eq!(*actor, child, "the child's arena was reclaimed on despawn");

    drop(guard);
}

/// Poll the host side of the bind-mount until all five records (three lifecycle +
/// two arena observations) have decoded, or a generous deadline elapses
/// (returning whatever streamed so the caller's `len` assert fails honestly).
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

/// Invoke `ckc --container <name> run <project dir>` against the live stdlib
/// and return its exit code.
fn run_ck(name: &str, src: &Path) -> i32 {
    let stdlib = repo_root().join("tests").join("corpus").join("stdlib");
    let status = Command::new(ck_binary())
        .args([
            "--container",
            ck_driver::container::TEST_CONTAINER,
            "--work",
            name,
            "run",
        ])
        .arg(src)
        .arg("--stdlib")
        .arg(&stdlib)
        .status()
        .expect("spawn the `ckc` binary");
    status.code().expect("`ck` exited with a status code")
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

/// A process-unique container name so concurrent tests never contend.
fn unique_name(prefix: &str) -> String {
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}-{}-{seq}", std::process::id())
}

/// Write `source` to a fresh per-call temp project dir holding one `Main.ck`
/// (a directory: the actor path needs the stdlib closure since FS8).
fn write_project(source: &str) -> PathBuf {
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("ck-5a-src-{}-{seq}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create source temp dir");
    std::fs::write(dir.join("Main.ck"), source).expect("write source file");
    dir
}

/// Build (once) and locate the `ckc` binary, returning its path.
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
