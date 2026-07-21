//! The **stateful-actor RUN** gate (owner, 2026-07-21: an actor's `state { }`
//! block IS a `let mut state: State` record; "zero difference between
//! `let x: u8 = 1` and `state { x: u8 }`"). A single actor whose `spawn` slot
//! READS and MUTATES its `state` field in place RUNs in pure CkLang over the
//! ordinary record + `let mut` laws — no ambient cell, no state region address,
//! no fact channel.
//!
//! `tests/corpus/actor_state` declares `state { count: Int = 0 }`; its `spawn`
//! body reads `count` (the default, 0), stores `count + 40` then `count + 2` in
//! place, and re-reads it into `verify`, which `Panic::raise`s `StateBroken`
//! unless the re-read is exactly 42. So the run is **crash-or-clean, exact by
//! value**: a stale read, a lost store, or a skipped default each yield a
//! different value → the raise fires → the lifecycle aborts (a non-`Normal`
//! despawn). A CLEAN run — exit 0 and the five-event `Main` lifecycle with a
//! `Normal` despawn — is the exact-value proof that the state record was built
//! (default written), mutated in place (`count with mut count + N` → an in-frame
//! store), and re-read correctly.
//!
//! This is the RUN gate the state-size slice (`arena_state_size_run`) could not
//! ship: that one proved the `state` block SIZES as a record; this one proves it
//! RUNs as a `let mut` record. Docker is a hard requirement, so this is not
//! `#[ignore]`d; a process-unique work dir plus a `Drop` guard keep it
//! parallel-safe and leak-free.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use ck_wire::{DespawnReason, MetaEvent};

use ck_driver::meta::{META_STREAM_FILE, StreamReader};
use ck_driver::run::work_dir_for;

/// The stateful actor runs its `spawn` body — read + in-place mutate + re-read
/// its `state` field — to a clean exit; the re-read is exactly the mutated value
/// (42), so `verify` does NOT raise and the `Main` lifecycle completes `Normal`.
#[test]
fn stateful_actor_spawn_reads_and_mutates_its_state_record() {
    let name = unique_name("ck-actor-state");
    let guard = Teardown::new(&name);
    let app = corpus_dir("actor_state");

    let (exit, stdout) = run_ck_capture(&name, &app);
    assert_eq!(
        exit,
        0,
        "the stateful actor should build its `state` record, mutate `count` in \
         place, re-read 42, and exit clean; a non-zero exit means `verify` \
         raised (a stale read / lost store / skipped default). stdout: {:?}",
        String::from_utf8_lossy(&stdout)
    );

    // The lifecycle framed it and completed NORMALLY — the `StateBroken` raise
    // never fired, so the re-read state word was exactly 42.
    let events = read_lifecycle(&work_dir_for(&name).join(META_STREAM_FILE));
    assert_clean_main_lifecycle(&events);
    drop(guard);
}

/// Assert the five-event `Main` lifecycle with a **`Normal`** despawn: root
/// supervisor → `Main` spawned under it → `Main` despawned `Normal` → the two
/// arena observations. A `Normal` despawn is the crash-or-clean discriminator —
/// a wrong state re-read would `Panic::raise` and abort before it.
fn assert_clean_main_lifecycle(events: &[MetaEvent]) {
    assert_eq!(
        events.len(),
        5,
        "three lifecycle events plus the two arena observations \
         (ArenaHighWater, ArenaReclaimed) at despawn = five, got {events:?}"
    );

    let MetaEvent::ActorSpawned {
        actor: root,
        parent,
        ..
    } = &events[0]
    else {
        panic!("event 0 must be ActorSpawned, got {:?}", events[0]);
    };
    assert_eq!(*parent, None, "the root supervisor has no parent");
    let root = *root;

    let MetaEvent::ActorSpawned {
        actor: child,
        parent,
        ..
    } = &events[1]
    else {
        panic!("event 1 must be ActorSpawned, got {:?}", events[1]);
    };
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
    assert_eq!(
        *reason,
        DespawnReason::Normal,
        "a clean run-to-completion — `verify` did not raise, so `count` held 42"
    );
}

/// Poll the host side of the bind-mount until all five lifecycle records have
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

/// `ck --container <shared test container> --work <name> run <dir> --stdlib
/// <repo stdlib>`, capturing stdout and returning `(exit_code, stdout_bytes)`.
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

/// A process-unique work name so concurrent tests never contend.
fn unique_name(prefix: &str) -> String {
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}-{}-{seq}", std::process::id())
}

/// The corpus project directory `<repo>/tests/corpus/<name>`.
fn corpus_dir(name: &str) -> PathBuf {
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
