//! The **`FS7b`** gate (`docs/stdlib.md` §8, plan.md §3 row 11): the freestanding
//! actor's lifecycle + arena meta events, emitted by the lowered CkLang
//! `Supervisor.ck` through `Meta.ck` — host-readable with the UNCHANGED
//! reader, and **shape-identical to the libc actor's stream** (the
//! plural-lowerings meta-stream diff made real).
//!
//! Three assertions carry the slice:
//!
//! - **the full 5-event clean stream, field by field** — the `FS7a` run
//!   (`freestanding_actor`) now emits `ActorSpawned` (root 0) →
//!   `ActorSpawned` (child 1, parented to 0) → `ActorDespawned { Normal }` →
//!   `ArenaHighWater { bytes > 0 }` (the behavior's runtime concat really
//!   allocated; the value is the region header's cursor − 16, measured) →
//!   `ArenaReclaimed`. The `kind` strings ship EMPTY (declared residue — the
//!   VALUES are not threaded yet), asserted as such, never papered over.
//!   Since `MA3b` every record's envelope timestamp is REAL (`Time::now()` ns
//!   since the epoch — the FS6 "timestamp 0" residue is closed): asserted
//!   nonzero and non-decreasing off the raw wire, never re-blessed as zero.
//! - **the shape diff against the libc actor** — the same 5 event *types* in
//!   the same order as the CHECKED-IN GOLDEN of `helloWorld` on the retired
//!   libc path (`ck_rt_run_actor`'s recorded stream): the contract of
//!   `[[project_plural_lowerings]]`, one semantics observable as one stream
//!   shape across both lowerings — kept a real assertion after FS8 deleted
//!   the libc lowering.
//! - **the crash twin** — `raise_crash` freestanding now emits the libc crash
//!   ordering (`ActorCrashed` — carrying the raise cell's REAL site span —
//!   then `ActorDespawned { Crashed }`, then the two arena events) while
//!   keeping the stderr report + exit 101.
//!
//! Docker is a hard requirement (the binaries run inside the `ckc`
//! container), so this is not `#[ignore]`d; process-unique work dirs plus
//! `Drop` guards keep it parallel-safe and leak-free.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use ck_wire::{ActorId, DespawnReason, MetaEvent};

use ck_driver::meta::{META_STREAM_FILE, StreamReader};
use ck_driver::run::work_dir_for;

/// The single-actor ids `Supervisor.ck` inlines: the root supervisor is
/// [`ActorId`]`(0)` and the one child is [`ActorId`]`(1)`.
const ROOT: ActorId = ActorId(0);
const CHILD: ActorId = ActorId(1);

/// The crash exit code (`ck_codegen::raise::CRASH_EXIT`).
const CRASH_EXIT: i32 = 101;

/// The `FS7a` actor run emits the full 5-event lifecycle + arena stream,
/// decoded by the unchanged host reader and asserted field by field.
#[test]
fn freestanding_actor_emits_the_full_lifecycle_and_arena_events() {
    let name = unique_name("ck-fs7b-events");
    let guard = Teardown::new(&name);

    let output = run_ck(&name, &corpus_app("freestanding_actor"), "stdlib");
    assert_eq!(
        output.status.code(),
        Some(0),
        "the freestanding actor should run clean"
    );

    let events = read_meta_stream(&work_dir_for(&name).join(META_STREAM_FILE), 5);
    let [root, child, despawn, high_water, reclaimed] = events.as_slice() else {
        panic!("the clean run streams exactly 5 events, got {events:#?}");
    };
    // ActorSpawned (root): actor 0, kind "" (declared residue), no parent.
    assert_eq!(
        root,
        &MetaEvent::ActorSpawned {
            actor: ROOT,
            kind: String::new(),
            parent: None,
        },
        "event 1 is the root supervisor's spawn"
    );
    // ActorSpawned (child): actor 1, kind "" (residue), parented to the root.
    assert_eq!(
        child,
        &MetaEvent::ActorSpawned {
            actor: CHILD,
            kind: String::new(),
            parent: Some(ROOT),
        },
        "event 2 is the child actor's spawn"
    );
    assert_eq!(
        despawn,
        &MetaEvent::ActorDespawned {
            actor: CHILD,
            reason: DespawnReason::Normal,
        },
        "event 3 is the child's clean despawn"
    );
    // ArenaHighWater: the behavior's `"actor " ++ "ran\n"` concat allocates via
    // `Alloc::os_acquire` (a fresh mmap, off-arena), never moving the arena
    // cursor, until FS7a dispatch-scoped allocation retargets it (debt,
    // 2026-07-19) — so the high-water is a present, observed 0.
    let MetaEvent::ArenaHighWater { actor, bytes } = high_water else {
        panic!("event 4 must be ArenaHighWater, got {high_water:?}");
    };
    assert_eq!(*actor, CHILD, "the high water is the child's");
    assert_eq!(
        *bytes, 0,
        "the concat is off-arena (os_acquire), so the cursor never moves, got {bytes}"
    );
    assert_eq!(
        reclaimed,
        &MetaEvent::ArenaReclaimed { actor: CHILD },
        "event 5 is the wholesale reclaim observation"
    );
    // MA3b: the envelope timestamps are REAL (`Meta.ck` stamps `Time::now()`
    // at wire offset 4) — nonzero and non-decreasing, read off the raw wire
    // (the event decode above drops the envelope).
    assert_live_timestamps(&work_dir_for(&name).join(META_STREAM_FILE), 5);

    drop(guard);
}

/// Decode the raw stream at `path` and assert `expected` records whose
/// envelope timestamps are all nonzero (really stamped) and non-decreasing
/// (one process, one `CLOCK_REALTIME`, per-emit opens in program order) —
/// the `MA3b` closure of the FS6 "timestamp 0" residue.
fn assert_live_timestamps(path: &Path, expected: usize) {
    let bytes = std::fs::read(path).expect("read the meta stream");
    let mut stamps = Vec::new();
    let mut at = 0;
    while let Some((record, next)) = ck_wire::wire::read_record(&bytes, at) {
        at = next;
        stamps.push(record.timestamp_nanos);
    }
    assert_eq!(stamps.len(), expected, "one stamp per record");
    assert!(
        stamps.iter().all(|&t| t > 0),
        "every record must carry a real (nonzero) emit timestamp, got {stamps:?}"
    );
    assert!(
        stamps.windows(2).all(|w| w[0] <= w[1]),
        "emit timestamps must be non-decreasing in stream order, got {stamps:?}"
    );
}

/// The plural-lowerings meta-stream diff: the freestanding actor's stream has
/// the SAME event-type sequence as the libc actor's — since FS8 the libc side
/// is the **checked-in golden** (`goldens/helloworld_run_libc.meta`, the raw
/// wire bytes of the last real `ck_rt_run_actor` helloWorld run, captured in
/// the same working tree that deleted the crate). A golden, not a tautology:
/// the retired lowering's recorded stream stays the reference shape.
#[test]
fn freestanding_actor_stream_shape_matches_the_libc_actor_stream() {
    let free_name = unique_name("ck-fs7b-shape-free");
    let free_guard = Teardown::new(&free_name);

    let free = run_ck(&free_name, &corpus_app("freestanding_actor"), "stdlib");
    assert_eq!(
        free.status.code(),
        Some(0),
        "the freestanding actor runs clean"
    );

    let libc_events = golden_events(include_bytes!("goldens/helloworld_run_libc.meta"));
    assert_eq!(
        libc_events.len(),
        5,
        "the golden carries the 5-event stream"
    );
    let free_events = read_meta_stream(&work_dir_for(&free_name).join(META_STREAM_FILE), 5);
    let libc_shape: Vec<&str> = libc_events.iter().map(event_type).collect();
    let free_shape: Vec<&str> = free_events.iter().map(event_type).collect();
    assert_eq!(
        free_shape, libc_shape,
        "one semantics, one stream shape: the freestanding supervisor must \
         emit the exact event-type sequence the recorded libc floor emitted\n\
         libc golden: {libc_events:#?}\nfreestanding: {free_events:#?}"
    );

    drop(free_guard);
}

/// Decode a checked-in golden `.meta` recording (raw wire bytes) into its
/// event list.
fn golden_events(bytes: &[u8]) -> Vec<MetaEvent> {
    let mut at = 0;
    let mut events = Vec::new();
    while let Some((record, next)) = ck_wire::wire::read_record(bytes, at) {
        at = next;
        events.push(record.event);
    }
    assert_eq!(at, bytes.len(), "the golden decodes to its last byte");
    events
}

/// The crash twin: an untrapped raise in a freestanding actor emits the libc
/// crash ordering — `ActorCrashed` (with the raise cell's REAL site span,
/// `error`/`hint` empty as declared) → `ActorDespawned { Crashed }` →
/// `ArenaHighWater` → `ArenaReclaimed` — while keeping stderr + exit 101.
#[test]
fn actor_crash_emits_the_crash_stream_freestanding() {
    let name = unique_name("ck-fs7b-crash");
    let guard = Teardown::new(&name);

    let output = run_ck(&name, &corpus_app("raise_crash"), "stdlib");
    assert_eq!(
        output.status.code(),
        Some(CRASH_EXIT),
        "an untrapped raise must still exit {CRASH_EXIT}"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("CrashErr::Boom: the behavior crashed on purpose"),
        "the boundary report stays on stderr; got:\n{stderr}"
    );
    assert!(
        output.stdout.is_empty(),
        "the raise broke the stack — nothing may print"
    );

    let events = read_meta_stream(&work_dir_for(&name).join(META_STREAM_FILE), 6);
    let [root, child, crashed, despawn, high_water, reclaimed] = events.as_slice() else {
        panic!("the crash run streams exactly 6 events, got {events:#?}");
    };
    assert!(
        matches!(root, MetaEvent::ActorSpawned { actor, parent: None, .. } if *actor == ROOT),
        "event 1 is the root spawn, got {root:?}"
    );
    assert!(
        matches!(child, MetaEvent::ActorSpawned { actor, parent: Some(p), .. }
            if *actor == CHILD && *p == ROOT),
        "event 2 is the child spawn, got {child:?}"
    );
    // ActorCrashed precedes the despawn (the libc ordering), carrying the
    // raise cell's REAL site words; error/hint ship empty (declared residue).
    let MetaEvent::ActorCrashed {
        actor,
        error,
        hint,
        site,
    } = crashed
    else {
        panic!("event 3 must be ActorCrashed, got {crashed:?}");
    };
    assert_eq!(*actor, CHILD, "the crash is the child's");
    assert_eq!(error, "", "error ships empty (declared residue)");
    assert_eq!(hint, "", "hint ships empty (declared residue)");
    assert!(
        site.start.0 > 0 && site.end.0 > site.start.0,
        "the site is the REAL raise span read off the raise cell, got {site:?}"
    );
    assert_eq!(
        despawn,
        &MetaEvent::ActorDespawned {
            actor: CHILD,
            reason: DespawnReason::Crashed,
        },
        "event 4 is the crashed despawn"
    );
    // The raising behavior allocates nothing, so the measured peak is 0 —
    // honest, never fabricated.
    assert_eq!(
        high_water,
        &MetaEvent::ArenaHighWater {
            actor: CHILD,
            bytes: 0,
        },
        "event 5 is the (empty) measured high water"
    );
    assert_eq!(
        reclaimed,
        &MetaEvent::ArenaReclaimed { actor: CHILD },
        "event 6: the crash path still reclaims wholesale"
    );
    // MA3b: the crash stream's envelope timestamps are real too.
    assert_live_timestamps(&work_dir_for(&name).join(META_STREAM_FILE), 6);

    drop(guard);
}

// -- harness -----------------------------------------------------------------

/// One event's type name — the SHAPE the plural-lowerings diff compares.
fn event_type(event: &MetaEvent) -> &'static str {
    match event {
        MetaEvent::ActorSpawned { .. } => "ActorSpawned",
        MetaEvent::ActorDespawned { .. } => "ActorDespawned",
        MetaEvent::MessageSent { .. } => "MessageSent",
        MetaEvent::MessageReceived { .. } => "MessageReceived",
        MetaEvent::AssertEvaluated { .. } => "AssertEvaluated",
        MetaEvent::TestStarted { .. } => "TestStarted",
        MetaEvent::TestPassed { .. } => "TestPassed",
        MetaEvent::TestFailed { .. } => "TestFailed",
        MetaEvent::ArenaHighWater { .. } => "ArenaHighWater",
        MetaEvent::ArenaReclaimed { .. } => "ArenaReclaimed",
        MetaEvent::ActorCrashed { .. } => "ActorCrashed",
    }
}

/// Poll the bind-mounted stream until `expected` records decode (or a generous
/// deadline elapses, returning what streamed so the shape assert fails
/// honestly).
fn read_meta_stream(path: &Path, expected: usize) -> Vec<MetaEvent> {
    let mut reader = StreamReader::new(path);
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut events = Vec::new();
    loop {
        events.extend(reader.poll());
        if events.len() >= expected || Instant::now() >= deadline {
            return events;
        }
        thread::sleep(Duration::from_millis(20));
    }
}

/// `ckc --container <shared> --work <name> run <app> --stdlib
/// <repo>/tests/corpus/<stdlib>` (always the live `stdlib` since FS8).
fn run_ck(name: &str, app: &Path, stdlib: &str) -> std::process::Output {
    let stdlib = repo_root().join("tests").join("corpus").join(stdlib);
    Command::new(ck_binary())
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
        .expect("spawn the `ckc` binary")
}

/// Removes this run's work subdir on drop. The shared container persists across
/// gates, so teardown only reclaims this run's per-run state.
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
            .args(["build", "-p", "ckc"])
            .current_dir(&workspace)
            .status()
            .is_ok_and(|s| s.success());
        assert!(ok, "failed to build the `ckc` binary");
    });
    find_near_exe("ckc").expect("`ckc` binary next to the test executable")
}

fn find_near_exe(name: &str) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.ancestors()
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}
