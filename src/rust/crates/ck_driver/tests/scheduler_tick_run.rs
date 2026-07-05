//! The **`MA3c-2b`** gate (`plan.md` row 14c): the KERNEL CYCLE + the
//! Scheduler actor — the owner's tick stone in today's spelling, end to end
//! with NO `fn main` driver: `spawn` registers a 25 ms tick against the
//! compiler-installed mailbox/clock handles in `state`, the KERNEL parks →
//! delivers due ticks → dispatches `receive<Msg>` run-to-completion (each
//! dispatch ending in the LOCKED per-dispatch arena reset), and the 4th tick
//! deregisters — the drain-exit.
//!
//! Four runtime proofs over `tests/corpus/scheduler_tick`:
//!
//! - **exit 0 = the count proof** (crash-or-clean, the `actor_state`
//!   precedent): the K=4 gate `verify(seen)` RAISES unless exactly 4 ticks
//!   dispatched (exit 101); the poison `receive<Int>` slot raises on any
//!   mis-routed envelope; a wrong payload word raises in `must_tick`.
//! - **parked, not spun**: the timed container re-exec must take ≥ 4 × 25 ms
//!   of wall clock (four REAL tick periods — a burst finishes in ms and
//!   lands far under; the `docker exec` overhead only ADDS, so only the
//!   lower bound is asserted — the `clock_tick` pattern).
//! - **the per-dispatch reset, observably**: each dispatch builds a 3-word
//!   list-literal transient (24 B) above the 5-field state block (40 B past
//!   the two arena header words), so `ArenaHighWater` must report EXACTLY
//!   40 + 24 = **64** — state + ONE dispatch's transient. WITHOUT the reset
//!   the four transients stack: 40 + 4 × 24 = 136 — the discriminator a
//!   reset-less kernel cannot pass.
//! - **the full lifecycle stream**: the same 5-event shape every actor golden
//!   pins (spawned root → spawned child → despawned Normal →
//!   `ArenaHighWater` → `ArenaReclaimed`) with live (nonzero,
//!   non-decreasing) timestamps — the
//!   kernel rides INSIDE the one `Supervisor::run` lifecycle.
//!
//! Freestanding as always: empty NEEDED, `nm -u` empty, no libc/`ck_rt`
//! symbols, size printed. The kernel cycle is genuinely unbounded, so every
//! container run here is wrapped in a HARD DEADLINE — a kernel that never
//! drain-exits fails loudly instead of hanging the suite.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use ck_wire::{ActorId, DespawnReason, MetaEvent};

use ck_driver::meta::{META_STREAM_FILE, StreamReader};
use ck_driver::run::work_dir_for;

/// The registered tick interval (25 ms — `Clock::register2(clock, 25000000, …)`).
const TICK_INTERVAL: Duration = Duration::from_millis(25);

/// The stone counts four ticks, then deregisters (the drain-exit trigger).
const EXPECTED_TICKS: u32 = 4;

/// The exact `ArenaHighWater` bytes: the 5-field state block (watermark 56 −
/// the 16 header bytes = 40) + ONE dispatch's 3-word list transient (24).
/// A kernel without the per-dispatch reset stacks all four transients:
/// 40 + 4 × 24 = 136 — this exact-value assert is the reset's observable.
const EXPECTED_HIGH_WATER: u64 = 40 + 24;

/// The single-actor ids `Supervisor.ck` inlines: root 0, the one child 1.
const ROOT: ActorId = ActorId(0);
const CHILD: ActorId = ActorId(1);

/// The kernel drives four parked ticks through its own mailbox and
/// drain-exits: exit 0, the exact high water, the 5-event stream, the
/// wall-clock floor, freestanding.
#[test]
fn the_kernel_dispatches_four_parked_ticks_and_drain_exits() {
    let app_name = "scheduler_tick";
    let name = unique_name(&format!("ck-{app_name}"));
    let guard = Teardown::new(&name);
    let app = corpus_app(app_name);

    // (1) compile + first run through `ckc`: crash-or-clean — exit 0 IS the
    // exact-count proof (verify raises unless seen == 4).
    let (exit, stderr) = run_ck(&name, &app);
    assert_eq!(
        exit, 0,
        "the stone's K=4 `verify` raises (exit 101) unless exactly \
         {EXPECTED_TICKS} ticks dispatched; stderr was:\n{stderr}"
    );

    // (2) the meta stream, BEFORE the timed re-exec re-stamps the file: the
    // full 5-event lifecycle — the kernel runs INSIDE the one supervised
    // lifecycle, so the shape matches every actor golden — with the
    // per-dispatch reset's exact high water.
    let stream = work_dir_for(&name).join(META_STREAM_FILE);
    let events = read_meta_stream(&stream, 5);
    let [root, child, despawn, high_water, reclaimed] = events.as_slice() else {
        panic!("the clean run streams exactly 5 events, got {events:#?}");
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
    assert_eq!(
        despawn,
        &MetaEvent::ActorDespawned {
            actor: CHILD,
            reason: DespawnReason::Normal,
        },
        "event 3: drain-exit is a NORMAL despawn"
    );
    let MetaEvent::ArenaHighWater { actor, bytes } = high_water else {
        panic!("event 4 must be ArenaHighWater, got {high_water:?}");
    };
    assert_eq!(*actor, CHILD, "the high water is the child's");
    assert_eq!(
        *bytes, EXPECTED_HIGH_WATER,
        "the per-dispatch reset caps the arena at state + ONE dispatch's \
         transient ({EXPECTED_HIGH_WATER}); a reset-less kernel stacks all \
         four transients (40 + 4 × 24 = 136)"
    );
    assert_eq!(
        reclaimed,
        &MetaEvent::ArenaReclaimed { actor: CHILD },
        "event 5 is the wholesale reclaim"
    );
    assert_live_timestamps(&stream, 5);

    // (3) freestanding: the sibling-gate properties.
    let binary = work_dir_for(&name).join(app_name);
    assert_freestanding_elf(&binary, "scheduler_tick stone");

    // (4) parked, not spun: re-exec the linked binary in the container,
    // timing exactly the exec — four real 25 ms periods put the wall clock
    // at ≥ 100 ms (exec overhead only adds; only the lower bound asserts).
    let floor = TICK_INTERVAL * EXPECTED_TICKS;
    let start = Instant::now();
    let exit = exec_in_container_with_deadline(&name, app_name, Duration::from_secs(30));
    let elapsed = start.elapsed();
    assert_eq!(exit, 0, "the re-exec'd stone drain-exits clean again");
    assert!(
        elapsed >= floor,
        "four 25 ms ticks are REAL TIME — the run must take at least \
         {floor:?} of wall clock (parked between ticks, never a burst); \
         took {elapsed:?}"
    );

    drop(guard);
}

// -- harness -----------------------------------------------------------------

/// `ckc … run` under a hard deadline (the kernel cycle is unbounded — a
/// drain-exit bug must FAIL, not hang the suite), returning `(exit, stderr)`.
fn run_ck(name: &str, app: &Path) -> (i32, String) {
    let stdlib = repo_root().join("tests").join("corpus").join("stdlib");
    let mut child = Command::new(ck_binary())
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
        .stderr(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .expect("spawn the `ckc` binary");
    let status = wait_with_deadline(&mut child, Duration::from_mins(2));
    let mut stderr = String::new();
    if let Some(pipe) = child.stderr.take() {
        use std::io::Read;
        let mut buf = String::new();
        let _ = std::io::BufReader::new(pipe).read_to_string(&mut buf);
        stderr = buf;
    }
    (status, stderr)
}

/// `docker exec` the already-linked binary under a hard deadline, returning
/// its exit code — the timed re-run that keeps compile time out of the
/// wall-clock figure (the `clock_tick` pattern + the kernel's deadline law).
fn exec_in_container_with_deadline(name: &str, bin: &str, deadline: Duration) -> i32 {
    let workdir = format!("/work/{name}");
    let binary = format!("/work/{name}/{bin}");
    let mut child = Command::new("docker")
        .args([
            "exec",
            "-w",
            &workdir,
            ck_driver::container::TEST_CONTAINER,
            &binary,
        ])
        .spawn()
        .expect("spawn `docker exec`");
    wait_with_deadline(&mut child, deadline)
}

/// Poll a child to completion within `deadline`; past it, kill and fail
/// loudly (a parked-forever kernel is a drain-exit bug, never a hang).
fn wait_with_deadline(child: &mut std::process::Child, deadline: Duration) -> i32 {
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait().expect("poll the child process") {
            return status.code().expect("the child exited with a code");
        }
        assert!(
            start.elapsed() < deadline,
            "the kernel did not drain-exit within {deadline:?} — killing the \
             run (a lost deregister parks the cycle forever)"
        );
        thread::sleep(Duration::from_millis(20));
    }
}

/// Poll the bind-mounted stream until `expected` records decode (or a
/// generous deadline elapses, returning what streamed so the shape assert
/// fails honestly).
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

/// The raw-wire envelope stamps: nonzero and non-decreasing (`MA3b`'s law).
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
        "every record carries a real emit timestamp, got {stamps:?}"
    );
    assert!(
        stamps.windows(2).all(|w| w[0] <= w[1]),
        "emit timestamps are non-decreasing in stream order, got {stamps:?}"
    );
}

/// The freestanding acceptance properties: empty NEEDED, no undefined
/// symbols, no libc/`ck_rt` symbols, low KB (size printed for the record).
fn assert_freestanding_elf(binary: &Path, label: &str) {
    let dynamic = run_tool("readelf", &["-d"], binary);
    assert!(
        !dynamic.contains("NEEDED"),
        "a freestanding static ELF must have no `NEEDED` entries; `readelf -d` was:\n{dynamic}"
    );
    let undefined = run_tool("nm", &["-u"], binary);
    assert!(
        undefined.trim().is_empty(),
        "a freestanding binary must have no undefined symbols; `nm -u` was:\n{undefined}"
    );
    let symbols = run_tool("nm", &[], binary);
    for forbidden in ["ck_rt", "printf", "malloc", "__libc"] {
        assert!(
            !symbols.contains(forbidden),
            "a freestanding binary must reference no `{forbidden}` symbol; `nm` contained it"
        );
    }
    let size = std::fs::metadata(binary).expect("binary metadata").len();
    println!("{label} binary: {size} bytes");
    assert!(
        size < 100 * 1024,
        "a freestanding kernel-stone binary should be low KB, was {size} bytes"
    );
}

/// Run one binutils tool over `binary`, returning stdout.
fn run_tool(tool: &str, args: &[&str], binary: &Path) -> String {
    let out = Command::new(tool)
        .args(args)
        .arg(binary)
        .output()
        .unwrap_or_else(|e| panic!("spawn `{tool}`: {e}"));
    String::from_utf8_lossy(&out.stdout).into_owned()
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

/// A process-unique work name so concurrent tests never contend.
fn unique_name(prefix: &str) -> String {
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}-{}-{seq}", std::process::id())
}

/// The corpus app directory `<repo>/tests/corpus/<name>`.
fn corpus_app(name: &str) -> PathBuf {
    repo_root().join("tests").join("corpus").join(name)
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
