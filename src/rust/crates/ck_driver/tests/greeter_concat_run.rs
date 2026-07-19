//! The **String concatenation** golden (slice S2): `ckc run` on the real
//! `tests/corpus/greeter` app, whose `greet(name)` logs `"Hi, " + name` — a
//! `String` literal concatenated with a `String` parameter. This is the whole S2
//! vertical end-to-end through the real `ckc` path: the front-end resolves the
//! closure, codegen lowers the `+` over `String` operands to `ck_rt_alloc` + two
//! `memcpy`s (the interim host allocator leaf; `ck_rt::entry::ck_rt_alloc`), the
//! result flows as the `(ptr, len)` argument to the `Log` leaf, and the program
//! prints exactly `Hi, world` between `Main`'s spawn and despawn events.
//!
//! The sibling `user_fn_call_run.rs` (S1) proves a parameter *passed through* a
//! user function; this proves that parameter *concatenated* with a literal — the
//! first runtime allocation. It gates the greeter acceptance directly: the actual
//! corpus app runs, so the test tracks what the app really does.
//!
//! Docker is a hard requirement (the program runs inside the `ckc` container), so
//! this is not `#[ignore]`d; a process-unique container name plus a `Drop` guard
//! keep it parallel-safe and leak-free — the same harness `user_fn_call_run.rs`
//! uses.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use ck_wire::{DespawnReason, MetaEvent};

use ck_driver::meta::{META_STREAM_FILE, StreamReader};
use ck_driver::run::work_dir_for;

/// Running the real greeter corpus app prints exactly the bytes `Hi, world` — the
/// `"Hi, "` literal concatenated at runtime with the `"world"` argument — framed
/// by the three-event `Main` lifecycle.
#[test]
fn greeter_concats_literal_and_argument_and_prints() {
    let name = unique_name("ck-greeter-concat");
    let guard = Teardown::new(&name);
    let project = repo_root().join("tests").join("corpus").join("greeter");

    let (exit, stdout) = run_ck_capture(&name, &project);
    assert_eq!(
        exit,
        0,
        "greeter should compile, run its spawn body's concatenating greet, and exit 0 (stdout: {:?})",
        String::from_utf8_lossy(&stdout)
    );

    // The literal and the argument were concatenated at runtime into one buffer.
    assert_eq!(
        stdout.as_slice(),
        b"Hi, world",
        "stdout should be exactly the concatenation of \"Hi, \" and \"world\", no trailing newline"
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

    // The two arena observations at despawn (slice M-start): the arena is
    // reclaimed wholesale on despawn (the no-leak invariant). The high-water is
    // now 0: greeter's `"Hi, " ++ name` concat allocates via `Alloc::os_acquire`
    // (a fresh mmap per concat), never moving the arena cursor, until FS7a
    // dispatch-scoped allocation retargets it (debt, 2026-07-19). We hold the
    // event's shape (present, the child's arena) and the reclaim.
    let MetaEvent::ArenaHighWater { actor, bytes } = &events[3] else {
        panic!("event 3 must be ArenaHighWater, got {:?}", events[3]);
    };
    assert_eq!(*actor, child, "the high-water is the child's arena");
    assert_eq!(
        *bytes, 0,
        "concat allocates via os_acquire off-arena until FS7a, so the cursor never moves, got {bytes}"
    );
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

// -- harness (mirrors user_fn_call_run.rs) -----------------------------------

/// `ckc --container <name> run <dir> --stdlib <repo stdlib>`, capturing stdout and
/// returning `(exit_code, stdout_bytes)`.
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
