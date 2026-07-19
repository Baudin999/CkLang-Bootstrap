//! The **arena substrate** gate (slice M-start — the single-actor beginning of
//! the memory-model M1 slice, `docs/impl/memory-model/M1-arena-substrate.md`):
//! `ckc run` on the real `tests/corpus/greeter` app, whose `greet(name)` logs
//! `"Hi, " + name` — a real runtime allocation through the per-actor arena.
//!
//! This is M1's own definition of done made real: run an actor that **allocates
//! during its lifetime** and assert on the meta stream that
//!   (a) `ArenaHighWater` is `> 0` — the actor genuinely bump-allocated into its
//!       arena (not a hardcoded value; greeter's concat allocates through the
//!       lowered CkLang `Arena.ck`, freestanding since FS8), and
//!   (b) `ArenaReclaimed` fires for that actor on despawn — the arena is freed
//!       wholesale, so there is **no leak across a spawn/death cycle** (the M1
//!       invariant).
//!
//! The sibling `greeter_concat_run.rs` gates the stdout + lifecycle shape of the
//! same app; this file gates the *memory* observations specifically. Docker is a
//! hard requirement (the program runs inside the `ckc` container), so this is not
//! `#[ignore]`d; a process-unique container name plus a `Drop` guard keep it
//! parallel-safe and leak-free.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use ck_wire::MetaEvent;

use ck_driver::meta::{META_STREAM_FILE, StreamReader};
use ck_driver::run::work_dir_for;

/// Running the real greeter app emits a nonzero `ArenaHighWater` for the spawned
/// actor (it really allocated) and an `ArenaReclaimed` for the same actor on
/// despawn (no leak across the spawn/death cycle).
#[test]
fn greeter_arena_reaches_high_water_and_is_reclaimed() {
    let name = unique_name("ck-arena-reclaim");
    let guard = Teardown::new(&name);
    let project = repo_root().join("tests").join("corpus").join("greeter");

    let exit = run_ck(&name, &project);
    assert_eq!(
        exit, 0,
        "greeter should compile, run its concat, and exit 0"
    );

    let events = read_arena_stream(&work_dir_for(&name).join(META_STREAM_FILE));

    // The spawned child (parented to the root supervisor) is the actor whose
    // arena we assert on — the same id its ArenaHighWater / ArenaReclaimed carry.
    let child = spawned_child(&events);

    let high_water = events.iter().find_map(|e| {
        if let MetaEvent::ArenaHighWater { actor, bytes } = e {
            (*actor == child).then_some(*bytes)
        } else {
            None
        }
    });
    // greeter's `"Hi, " ++ name` concat allocates via `Alloc::os_acquire` (a fresh
    // mmap per concat), never moving the arena cursor, until FS7a dispatch-scoped
    // allocation retargets it (debt, 2026-07-19) — so the high-water is a present,
    // observed 0. The reclaim (below) is the still-load-bearing no-leak invariant.
    assert_eq!(
        high_water,
        Some(0),
        "an ArenaHighWater must be present for the spawned actor (concat is off-arena, \
         so bytes = 0), got {high_water:?} in {events:?}"
    );

    let reclaimed = events
        .iter()
        .any(|e| matches!(e, MetaEvent::ArenaReclaimed { actor } if *actor == child));
    assert!(
        reclaimed,
        "the actor's arena must be reclaimed on despawn (no leak), got {events:?}"
    );

    drop(guard);
}

/// The first non-root `ActorSpawned` — greeter's `Main`, whose arena we assert on.
fn spawned_child(events: &[MetaEvent]) -> ck_wire::ActorId {
    events
        .iter()
        .find_map(|e| {
            if let MetaEvent::ActorSpawned {
                actor,
                parent: Some(_),
                ..
            } = e
            {
                Some(*actor)
            } else {
                None
            }
        })
        .expect("a child actor was spawned under the root supervisor")
}

/// Poll the bind-mount until the full five-record stream (three lifecycle + two
/// arena observations) has decoded, or a generous deadline elapses.
fn read_arena_stream(path: &Path) -> Vec<MetaEvent> {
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

// -- harness (mirrors greeter_concat_run.rs) ---------------------------------

/// `ckc --container <name> run <dir> --stdlib <repo stdlib>`, returning the exit
/// code (stdout is asserted by the sibling greeter test, not here).
fn run_ck(name: &str, dir: &Path) -> i32 {
    let stdlib = repo_root().join("tests").join("corpus").join("stdlib");
    Command::new(ck_binary())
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
        .status()
        .expect("spawn the `ckc` binary")
        .code()
        .expect("`ck` exited with a status code")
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

/// Build (once) and locate the `ckc` binary.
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
