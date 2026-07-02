//! F4 gating goldens for the meta-stream wire + the floor's `emit_meta_event`.
//!
//! Two fixtures:
//!
//! - `meta_event_shape` runs host-side (no container): it serializes one of each
//!   current `MetaEvent` variant through the shared `ck_rt::wire` codec — the
//!   exact routine the floor writes with and the host reads with — and asserts
//!   each round-trips, body and framed.
//!
//! - `meta_first_event` stands up the real F3 container path: it compiles
//!   `fn main() -> Int { 0 }` via F1+F2, links it against the floor staticlib,
//!   drops it in the bind-mount, and `docker exec`s it with
//!   `CK_META_STREAM=/work/meta.stream` set. The floor's boot hook emits one
//!   `TestStarted`; the host streams it back through the mount with the
//!   dependency-free `StreamReader`. A deliberate, env-gated boot hold keeps the
//!   binary alive after the emit so the host can prove it read the event *while
//!   the binary was still running* (the exec thread has not yet delivered an
//!   exit code at the moment the event arrives) — real streaming, not
//!   read-after-exit.
//!
//! Docker is a hard F3 requirement, so `meta_first_event` is not `#[ignore]`d. A
//! `Drop` guard tears the container down even on a panicking assert.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use ck_rt::wire;
use ck_rt::{ActorId, AssertKind, DespawnReason, FailedAssert, MetaEvent};

use ck_driver::compile::compile_main_object;
use ck_driver::container;
use ck_driver::link;
use ck_driver::meta::{META_STREAM_FILE, StreamReader};
use ck_driver::run::work_dir_for;

/// Milliseconds the floor holds after the boot emit, gated by `CK_BOOT_HOLD_MS`.
/// Long enough that the host reliably reads the streamed event before the binary
/// exits, even on a slow machine — the streaming proof depends on this margin.
const BOOT_HOLD_MS: u64 = 1500;

// -- meta_event_shape --------------------------------------------------------

/// Serialize one of each current `MetaEvent` variant (stub values) through the
/// shared wire codec and assert both the body and the framed record round-trip.
#[test]
fn meta_event_shape() {
    for event in shape_samples() {
        let body = wire::serialize(&event);
        assert_eq!(
            wire::deserialize(&body),
            Some(event.clone()),
            "body round-trip for {event:?}"
        );

        let stamp = 4_242u64;
        let framed = wire::frame(&event, stamp);
        let (record, next) = wire::read_record(&framed, 0)
            .unwrap_or_else(|| panic!("framed round-trip for {event:?}"));
        assert_eq!(record.event, event, "framed event round-trip for {event:?}");
        assert_eq!(
            record.timestamp_nanos, stamp,
            "framed timestamp round-trip for {event:?}"
        );
        assert_eq!(next, framed.len(), "record consumes the whole frame");
    }
}

fn site() -> ck_span::Span {
    ck_span::Span {
        file: ck_span::FileId(0),
        start: ck_span::BytePos(4),
        end: ck_span::BytePos(9),
    }
}

fn shape_samples() -> Vec<MetaEvent> {
    let mut samples = vec![
        MetaEvent::ActorSpawned {
            actor: ActorId(1),
            kind: "RootSupervisor".to_owned(),
            parent: None,
        },
        MetaEvent::ActorDespawned {
            actor: ActorId(1),
            reason: DespawnReason::Normal,
        },
        MetaEvent::MessageSent {
            from: ActorId(1),
            to: ActorId(2),
            type_name: "Ping".to_owned(),
        },
        MetaEvent::MessageReceived {
            by: ActorId(2),
            type_name: "Ping".to_owned(),
        },
    ];
    samples.extend(shape_samples_with_payloads());
    samples
}

fn shape_samples_with_payloads() -> Vec<MetaEvent> {
    vec![
        MetaEvent::AssertEvaluated {
            actor: ActorId(1),
            kind: AssertKind::Guard,
            predicate: "x == 1".to_owned(),
            passed: false,
            hint: Some("must hold".to_owned()),
            site: site(),
        },
        MetaEvent::TestStarted {
            actor: ActorId(0),
            test_name: "main".to_owned(),
        },
        MetaEvent::TestPassed {
            actor: ActorId(0),
            test_name: "main".to_owned(),
        },
        MetaEvent::TestFailed {
            actor: ActorId(0),
            test_name: "checks".to_owned(),
            failed: vec![FailedAssert {
                kind: AssertKind::Soft,
                predicate: "p".to_owned(),
                hint: None,
                site: site(),
            }],
        },
        MetaEvent::ActorCrashed {
            actor: ActorId(1),
            error: "CrashErr::Boom".to_owned(),
            hint: "the behavior crashed on purpose".to_owned(),
            site: site(),
        },
    ]
}

// -- meta_first_event --------------------------------------------------------

/// A trivial binary boots in the container, the floor emits one `TestStarted`,
/// and the host streams it back through the bind-mount *while the binary runs*.
#[test]
fn meta_first_event() {
    let name = unique_name("ck-meta");
    let guard = Teardown::new(&name);

    let work = work_dir_for(&name);
    std::fs::create_dir_all(&work).expect("create work dir");
    let meta_path = work.join(META_STREAM_FILE);
    let _ = std::fs::remove_file(&meta_path);
    link_program_into(&work);
    container::ensure(&name, &work).expect("start container");

    // Run the binary on a background thread so the host can read the stream
    // while it is still executing (the deliberate boot hold keeps it alive).
    let (tx, rx) = mpsc::channel();
    let run_name = name.clone();
    let runner = thread::spawn(move || {
        let code = docker_exec_held(&run_name, "main");
        tx.send(code).expect("send exit code");
    });

    let mut reader = StreamReader::new(&meta_path);
    let events = poll_for_first_event(&mut reader);
    assert_eq!(events.len(), 1, "host must stream exactly one event");

    // Streaming proof: the binary is still holding, so no exit code has arrived.
    assert!(
        matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)),
        "host read the event while the binary was still running (boot hold)"
    );

    let MetaEvent::TestStarted { actor, test_name } = &events[0] else {
        panic!("expected TestStarted, got {:?}", events[0]);
    };
    assert_eq!(*actor, ActorId(0), "stub boot actor is the root");
    assert_eq!(test_name, "main", "stub boot test name");

    let code = rx
        .recv_timeout(Duration::from_secs(20))
        .expect("binary exits");
    assert_eq!(code, 0, "trivial program exits 0");

    // No second event ever appears: exactly one boot emit.
    let mut total = events;
    total.extend(reader.poll());
    assert_eq!(total.len(), 1, "exactly one event, no more");

    runner.join().expect("join runner");
    drop(guard);
}

/// Poll the host side of the bind-mount until the first record is decoded, or a
/// generous deadline elapses (failing the test honestly if nothing streamed).
fn poll_for_first_event(reader: &mut StreamReader) -> Vec<MetaEvent> {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let events = reader.poll();
        if !events.is_empty() {
            return events;
        }
        assert!(
            Instant::now() < deadline,
            "no meta event streamed before the deadline"
        );
        thread::sleep(Duration::from_millis(20));
    }
}

/// Compile `fn main() -> Int { 0 }` via F1+F2 and link it into `work` as `main`.
fn link_program_into(work: &Path) {
    let src = write_source("mod Meta\n\nfn main() -> Int { 0 }\n");
    let object = compile_main_object(&src).expect("compile main object");
    let floor = floor_lib();
    link::link_executable_at(&object, &floor, work, "main").expect("link executable");
}

/// `docker exec` the binary with both the meta-stream path and the deliberate
/// boot hold set, returning its exit code.
fn docker_exec_held(name: &str, bin: &str) -> i32 {
    let meta_env = format!("{}=/work/{META_STREAM_FILE}", ck_rt::META_STREAM_ENV);
    let hold_env = format!("{}={BOOT_HOLD_MS}", ck_rt::BOOT_HOLD_ENV);
    let status = Command::new("docker")
        .args([
            "exec",
            "-e",
            &meta_env,
            "-e",
            &hold_env,
            name,
            &format!("/work/{bin}"),
        ])
        .status()
        .expect("docker exec");
    status.code().unwrap_or(128)
}

// -- harness -----------------------------------------------------------------

/// Removes its container (`docker rm -f`) and work dir on drop — so a panicking
/// assert still leaves no leaked container behind.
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
        let _ = Command::new("docker")
            .args(["rm", "-f", &self.name])
            .output();
        let _ = std::fs::remove_dir_all(work_dir_for(&self.name));
    }
}

/// A process-unique container name so concurrent tests never contend.
fn unique_name(prefix: &str) -> String {
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}-{}-{seq}", std::process::id())
}

/// Write `source` to a fresh per-call temp `main.ck` (stem `main` → binary name).
fn write_source(source: &str) -> PathBuf {
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("ck-f4-src-{}-{seq}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create source temp dir");
    let path = dir.join("main.ck");
    std::fs::write(&path, source).expect("write source file");
    path
}

/// Locate `libck_rt.a` near the test binary, building `ck_rt` first if the test
/// scheduler has not emitted the staticlib yet (it is not a dep of this binary).
fn floor_lib() -> PathBuf {
    static BUILD: Once = Once::new();
    BUILD.call_once(|| {
        let workspace = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .expect("workspace root from ck_driver manifest dir")
            .to_path_buf();
        let ok = Command::new(env!("CARGO"))
            .args(["build", "-p", "ck_rt"])
            .current_dir(&workspace)
            .status()
            .is_ok_and(|s| s.success());
        assert!(ok, "failed to build the ck_rt static library");
    });
    link::find_floor_lib().expect("libck_rt.a next to the test executable")
}
