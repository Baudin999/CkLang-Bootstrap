//! The **FS8** gate (`plan.md` §3 row 13, `docs/stdlib.md` §8 FS8 row — the goal of
//! the whole plan): every entry path links freestanding on the **DEFAULT**
//! stdlib path — no `--stdlib`, no `CK_STDLIB`; the compiled-in default is the
//! live CkLang stdlib, and the `ck_rt` crate / `libck_rt.a` / `stdlib_old/` no
//! longer exist to fall back to.
//!
//! Two assertions carry the slice's definition of done:
//!
//! - **helloWorld** — `ckc run tests/corpus/helloWorld` (default stdlib)
//!   produces a freestanding static ELF (empty `NEEDED`, `nm -u` empty, no
//!   libc/`ck_rt` symbols, low KB), prints exactly `hello, world`, exits 0,
//!   and emits the full 5-event actor + arena meta stream **field-for-field
//!   shape-equal to the checked-in libc golden**
//!   (`goldens/helloworld_run_libc.meta` — the retired `ck_rt_run_actor`
//!   lowering's recorded stream; the declared `FS7b` residue is that the
//!   freestanding `kind` strings ship empty. Timestamps are REAL since `MA3b`
//!   — the shape diff compares event types, envelope-free by construction).
//! - **greeter** — `ckc run tests/corpus/greeter` prints exactly `Hi, world`
//!   and exits 0 on the same default path (its `ckc test` twin is gated by
//!   `freestanding_test_run.rs`, also on the default path).
//!
//! Docker + host binutils (`readelf`, `nm`) are hard requirements, so this is
//! not `#[ignore]`d; process-unique work dirs plus `Drop` guards keep it
//! parallel-safe and leak-free.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use ck_wire::{ActorId, DespawnReason, MetaEvent};

use ck_driver::meta::{META_STREAM_FILE, StreamReader};
use ck_driver::run::work_dir_for;

/// The libc / `ck_rt` symbols a freestanding binary must not reference.
const FORBIDDEN_SYMBOLS: &[&str] = &["ck_rt_", "printf", "malloc", "memcpy", "memcmp", "__libc"];

/// `ckc run tests/corpus/helloWorld` on the DEFAULT stdlib path: freestanding
/// ELF, `hello, world`, exit 0, the full 5-event stream golden-shape-diffed.
#[test]
fn hello_world_runs_freestanding_on_the_default_stdlib_path() {
    let name = unique_name("ck-fs8-hello");
    let guard = Teardown::new(&name);

    let output = run_ck_default(&name, &corpus_app("helloWorld"));
    assert_eq!(output.status.code(), Some(0), "helloWorld exits clean");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(
        stdout, "hello, world",
        "helloWorld prints exactly its line (raw `Floor::write_bytes` bytes — no \
         trailing newline in the source literal)"
    );

    let binary = work_dir_for(&name).join("helloWorld");
    assert_freestanding_elf(&binary);

    // The 5-event stream, field by field (kind strings empty — the declared
    // FS7b residue; the actor really allocated for its runtime String).
    let events = read_meta_stream(&work_dir_for(&name).join(META_STREAM_FILE), 5);
    let [root, child, despawn, high_water, reclaimed] = events.as_slice() else {
        panic!("the clean run streams exactly 5 events, got {events:#?}");
    };
    assert_eq!(
        root,
        &MetaEvent::ActorSpawned {
            actor: ActorId(0),
            kind: String::new(),
            parent: None,
        }
    );
    assert_eq!(
        child,
        &MetaEvent::ActorSpawned {
            actor: ActorId(1),
            kind: String::new(),
            parent: Some(ActorId(0)),
        }
    );
    assert_eq!(
        despawn,
        &MetaEvent::ActorDespawned {
            actor: ActorId(1),
            reason: DespawnReason::Normal,
        }
    );
    assert!(
        matches!(
            high_water,
            MetaEvent::ArenaHighWater {
                actor: ActorId(1),
                ..
            }
        ),
        "event 4 is the child's ArenaHighWater, got {high_water:?}"
    );
    assert_eq!(reclaimed, &MetaEvent::ArenaReclaimed { actor: ActorId(1) });

    // The plural-lowerings diff against the checked-in libc golden: same
    // event-type sequence as the retired `ck_rt_run_actor` recording.
    let golden = golden_events(include_bytes!("goldens/helloworld_run_libc.meta"));
    let golden_shape: Vec<&str> = golden.iter().map(event_type).collect();
    let free_shape: Vec<&str> = events.iter().map(event_type).collect();
    assert_eq!(
        free_shape, golden_shape,
        "helloWorld's freestanding stream shape must equal the libc golden's"
    );

    drop(guard);
}

/// `ckc run tests/corpus/greeter` on the DEFAULT stdlib path: prints
/// `Hi, world` (the runtime concat through the CkLang `Arena.ck`), exits 0 —
/// the ledger's "greeter live-stdlib run" row, formally gated.
#[test]
fn greeter_runs_freestanding_on_the_default_stdlib_path() {
    let name = unique_name("ck-fs8-greeter");
    let guard = Teardown::new(&name);

    let output = run_ck_default(&name, &corpus_app("greeter"));
    assert_eq!(output.status.code(), Some(0), "greeter exits clean");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(
        stdout, "Hi, world",
        "greeter greets through the concat (raw bytes, no trailing newline)"
    );

    let binary = work_dir_for(&name).join("greeter");
    assert_freestanding_elf(&binary);

    drop(guard);
}

// -- harness -------------------------------------------------------------------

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

/// Decode a checked-in golden `.meta` recording (raw wire bytes).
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

/// `ckc --container <shared> --work <name> run <app>` with **no** `--stdlib`
/// and `CK_STDLIB` explicitly cleared: the compiled-in default must resolve
/// the live stdlib (the FS8 flip under test).
fn run_ck_default(name: &str, app: &Path) -> std::process::Output {
    Command::new(ck_binary())
        .env_remove("CK_STDLIB")
        .args([
            "--container",
            ck_driver::container::TEST_CONTAINER,
            "--work",
            name,
            "run",
        ])
        .arg(app)
        .output()
        .expect("spawn the `ckc` binary")
}

/// Poll the bind-mounted stream until `expected` records decode (or a generous
/// deadline elapses, returning what streamed so the assert fails honestly).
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

/// Assert `binary` is a genuine freestanding static ELF: empty NEEDED, no
/// undefined symbols, no libc/`ck_rt` symbols, low KB.
fn assert_freestanding_elf(binary: &Path) {
    let out = Command::new("readelf")
        .arg("-d")
        .arg(binary)
        .output()
        .expect("run `readelf -d`");
    let dynamic = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(
        !dynamic.contains("NEEDED"),
        "a freestanding static ELF must have no `NEEDED` entries; `readelf -d` was:\n{dynamic}"
    );
    let out = Command::new("nm")
        .arg("-u")
        .arg(binary)
        .output()
        .expect("run `nm -u`");
    let undefined = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(
        undefined.trim().is_empty(),
        "a freestanding binary must have no undefined symbols; `nm -u` was:\n{undefined}"
    );
    let out = Command::new("nm").arg(binary).output().expect("run `nm`");
    let symbols = String::from_utf8_lossy(&out.stdout).into_owned();
    for forbidden in FORBIDDEN_SYMBOLS {
        assert!(
            !symbols.contains(forbidden),
            "a freestanding binary must reference no `{forbidden}` symbol; `nm` contained it"
        );
    }
    let bytes = std::fs::metadata(binary).map_or(0, |m| m.len());
    assert!(
        bytes > 0 && bytes < 100_000,
        "a freestanding binary reads as low KB (the libc binaries were ~2.1 MB), got {bytes}"
    );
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
