//! The **LC10 crash** gate (`docs/decisions/decisions-error-and-type-model.md` §0): an actor
//! whose behavior raises with NO `trap` **crashes — and that is a VALID
//! outcome** — *provided* the supervisor observes it and the meta stream
//! records **why**. This test asserts exactly that contract; the crash is the
//! observed behavior under test, never a test-suite failure.
//!
//! `tests/corpus/raise_crash`'s behavior raises `CrashErr::Boom` with no trap
//! anywhere in the stack. Observables:
//!
//! - `ckc run` exits **101** (the crash exit) — never a silent 0;
//! - the stream carries **`ActorCrashed`** with the crash reason as
//!   first-class metadata: the actor and the REAL raise-site span (the
//!   `error`/`hint` STRINGS ship empty — the declared `FS7b` residue; the full
//!   text reaches stderr);
//! - the actor's despawn reason flips to **`Crashed`** (the supervisor
//!   observed the crash), and the arena events still follow (the arena is
//!   reclaimed even on the crash path — no leak across a crash).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use ck_wire::{DespawnReason, MetaEvent};

use ck_driver::meta::{META_STREAM_FILE, StreamReader};
use ck_driver::run::work_dir_for;

/// The crash exit code (`ck_codegen::raise::CRASH_EXIT`) — an unhandled raise
/// is never a silent 0.
const CRASH_EXIT: i32 = 101;

/// An untrapped raise crashes the actor: nonzero exit, `ActorCrashed` with
/// the reason on the meta stream, despawn `Crashed`, arena still reclaimed.
#[test]
fn an_untrapped_raise_crashes_the_actor_and_the_meta_stream_records_why() {
    let name = unique_name("ck-raise-crash");
    let guard = Teardown::new(&name);
    let app = corpus_app("raise_crash");

    let exit = run_ck(&name, &app);
    assert_eq!(
        exit, CRASH_EXIT,
        "an untrapped raise must exit {CRASH_EXIT}; 0 means the crash was swallowed"
    );

    let events = read_crash_stream(&work_dir_for(&name).join(META_STREAM_FILE));
    assert_eq!(
        events.len(),
        6,
        "spawn(root) + spawn(child) + ActorCrashed + Despawned(Crashed) + \
         ArenaHighWater + ArenaReclaimed; got {events:#?}"
    );

    let MetaEvent::ActorSpawned { actor: child, .. } = &events[1] else {
        panic!(
            "event 1 must be the child ActorSpawned, got {:?}",
            events[1]
        );
    };
    let child = *child;

    // The crash reason is first-class metadata: actor, error type, hint, site.
    // FS7b/FS8 residue, declared (plan.md §4): the freestanding `Meta.ck` has
    // no surface String constructor for the raise cell's raw `(ptr, len)`
    // words yet, so `error`/`hint` ship EMPTY — asserted as such, never
    // papered over; the STDERR report (asserted by
    // `freestanding_actor_events_run.rs`) carries the full
    // `CrashErr::Boom: the behavior crashed on purpose` text. The site span
    // is the raise cell's REAL source span.
    let MetaEvent::ActorCrashed {
        actor,
        error,
        hint,
        site,
    } = &events[2]
    else {
        panic!("event 2 must be ActorCrashed, got {:?}", events[2]);
    };
    assert_eq!(*actor, child, "the crashed actor is the spawned child");
    assert_eq!(error, "", "error ships empty (declared FS7b residue)");
    assert_eq!(hint, "", "hint ships empty (declared FS7b residue)");
    assert!(
        site.end > site.start,
        "the raise-site span is real (non-empty), got {site:?}"
    );

    // The supervisor observed the crash: despawn reason `Crashed`.
    let MetaEvent::ActorDespawned { actor, reason } = &events[3] else {
        panic!("event 3 must be ActorDespawned, got {:?}", events[3]);
    };
    assert_eq!(*actor, child);
    assert_eq!(
        *reason,
        DespawnReason::Crashed,
        "the despawn reason flips to Crashed on an unhandled raise"
    );

    // No leak across a crash: the arena events still close the lifecycle.
    assert!(
        matches!(events[4], MetaEvent::ArenaHighWater { actor, .. } if actor == child),
        "event 4 must be the child's ArenaHighWater, got {:?}",
        events[4]
    );
    assert!(
        matches!(events[5], MetaEvent::ArenaReclaimed { actor } if actor == child),
        "event 5 must be the child's ArenaReclaimed, got {:?}",
        events[5]
    );

    drop(guard);
}

// -- harness ------------------------------------------------------------------

/// Poll the bind-mounted stream until all six records decode (or a generous
/// deadline elapses, returning what streamed so the `len` assert fails
/// honestly).
fn read_crash_stream(path: &Path) -> Vec<MetaEvent> {
    let mut reader = StreamReader::new(path);
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut events = Vec::new();
    loop {
        events.extend(reader.poll());
        if events.len() >= 6 || Instant::now() >= deadline {
            return events;
        }
        thread::sleep(Duration::from_millis(20));
    }
}

fn run_ck(name: &str, app: &Path) -> i32 {
    // FS8: the live stdlib is THE stdlib — the crash stream is emitted by the
    // lowered CkLang `Supervisor.ck`/`Meta.ck` (FS7b), freestanding.
    let stdlib = repo_root().join("tests").join("corpus").join("stdlib");
    let status = Command::new(ck_binary())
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
        .status()
        .expect("spawn the `ckc` binary");
    status.code().expect("`ck` exited with a status code")
}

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
