//! The **FS-test / FS8** gate (`docs/stdlib.md` §8, plan.md §3 rows 12–13): `ckc
//! test` compiles a **freestanding** test binary — the test lifecycle runs in
//! the lowered CkLang `Test.ck`/`Assert.ck` over
//! `Meta.ck`/`Arena.ck`/`Supervisor.ck` — with a meta stream
//! **event-identical to the recorded libc run's** and no libc/`ck_rt` symbol
//! in the binary.
//!
//! **The libc twin is a checked-in GOLDEN since FS8** (`goldens/*.meta`, raw
//! wire bytes captured from the last real `ck_rt`/libc run in the same
//! working tree that deleted it): the plural-lowerings meta-stream diff stays
//! a real assertion against the retired lowering's recorded stream — never a
//! tautology of the freestanding path against itself.
//!
//! Two assertions carry the slice:
//!
//! - **`soft_asserts` freestanding, both directions** — the P2.1 fixture's
//!   intentional pass/fail pattern is preserved (suite exit `1`), the binary
//!   is a genuine freestanding static ELF, and the decoded stream —
//!   `TestStarted` / `AssertEvaluated` (real predicate + hint text, via the
//!   `append_str` byte-copy form) / `TestPassed` / `TestFailed` **with the
//!   wire-encoded failed-assert list** — equals the recorded libc golden's
//!   event-for-event. Two declared, asserted differences: the envelope
//!   timestamps (the golden's are `0` — recorded pre-`MA3b`; the live stream's
//!   are REAL `Time::now()` stamps, asserted nonzero + non-decreasing; the
//!   event-level comparison drops the envelope, which is exactly the honest
//!   normalization of a now-live field) and the site's `FileId` (the golden
//!   was recorded against the bigger `stdlib_old` closure, so the app file
//!   had a different id; byte offsets are identical) — the comparison
//!   normalizes the file id and NOTHING else at the event level.
//! - **the greeter** — the owner's Done-when: `greet_uses_the_name` passes
//!   freestanding (exit 0) with the full mock machinery working over
//!   `Arena.ck` (the `Log` mock's state region + `List<LogLine>` append route
//!   through the retargeted CkLang `Arena::alloc`; `String ==` byte-compares
//!   via the CFG loop, no `memcmp`), stream event-identical to the libc run.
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

use ck_span::FileId;
use ck_wire::MetaEvent;

use ck_driver::meta::{META_STREAM_FILE, StreamReader};
use ck_driver::run::work_dir_for;

/// The libc / `ck_rt` symbols a freestanding binary must not reference.
const FORBIDDEN_SYMBOLS: &[&str] = &["ck_rt_", "printf", "malloc", "memcpy", "memcmp", "__libc"];

/// `soft_asserts` under `ckc test --stdlib <live>`: a freestanding static ELF
/// whose stream is event-identical to the libc run's (file id normalized),
/// with the intentional failing direction preserved (suite exit 1).
#[test]
fn soft_asserts_run_freestanding_with_a_libc_identical_stream() {
    let free_name = unique_name("ck-fstest-soft-free");
    let free_guard = Teardown::new(&free_name);
    let app = corpus_app("soft_asserts");

    let free_exit = run_ck(&free_name, &app, "stdlib");
    assert_eq!(
        free_exit, 1,
        "the freestanding suite preserves the failing direction (the golden's \
         libc run exited 1 — one failing test)"
    );

    // The binary is genuinely freestanding: empty NEEDED, no undefined
    // symbols, no libc/`ck_rt` symbols, low KB (the libc twin is ~2.1 MB).
    let binary = work_dir_for(&free_name).join("soft_asserts");
    assert_freestanding_elf(&binary);

    // Event-identical streams (6 records: 2× started, 2× evaluated, passed,
    // failed-with-entries), the site FileId normalized (closure-composition
    // artifact — see the module docs), nothing else. The libc side is the
    // checked-in golden recording.
    let libc_events = golden_events(include_bytes!("goldens/soft_asserts_test_libc.meta"));
    assert_eq!(
        libc_events.len(),
        6,
        "the golden carries the full 6 records"
    );
    let free_events = read_meta_stream(&work_dir_for(&free_name).join(META_STREAM_FILE), 6);
    assert_eq!(
        normalize(&free_events),
        normalize(&libc_events),
        "one semantics, one stream: the CkLang test floor must emit the libc \
         floor's exact events\nlibc: {libc_events:#?}\nfreestanding: {free_events:#?}"
    );

    // The failed test's wire-encoded FailedAssert entry decoded — predicate
    // text + hint accumulated by the CkLang `Assert.ck`, framed by `Test.ck`.
    let failed = free_events.iter().find_map(|e| match e {
        MetaEvent::TestFailed {
            test_name, failed, ..
        } if test_name == "one_equals_two" => Some(failed),
        _ => None,
    });
    let failed = failed.expect("the failing test emits TestFailed");
    assert_eq!(failed.len(), 1, "exactly one failed soft assert");
    assert_eq!(failed[0].predicate, "1 == 2");
    assert_eq!(failed[0].hint.as_deref(), Some("one should not equal two"));

    // MA3b: the live stream's envelope timestamps are REAL — including the
    // `TestFailed` record, whose verdict-time length store spills over the
    // stamp field and is re-stamped after (Test.ck's strictly-increasing
    // verdict stores). Asserted off the raw wire; the golden's are 0
    // (recorded pre-MA3b) and the event-level diff above drops the envelope.
    assert_live_timestamps(&work_dir_for(&free_name).join(META_STREAM_FILE), 6);

    drop(free_guard);
}

/// The greeter under `ckc test --stdlib <live>`: the one test passes
/// freestanding — the `Log` mock's state region + list append working over the
/// retargeted CkLang `Arena::alloc` — with the libc run's exact events.
#[test]
fn greeter_test_passes_freestanding_with_the_mock_over_arena() {
    let free_name = unique_name("ck-fstest-greet-free");
    let free_guard = Teardown::new(&free_name);
    let app = corpus_app("greeter");

    // The DEFAULT stdlib path — the ledger's "greeter live-stdlib" row: no
    // `--stdlib` flag, the compiled-in default resolves the live stdlib.
    let free_exit = run_ck_default_stdlib(&free_name, &app);
    assert_eq!(free_exit, 0, "the freestanding greeter suite passes");

    let binary = work_dir_for(&free_name).join("greeter");
    assert_freestanding_elf(&binary);

    // Re-recorded post-Operators-B2: the greeter's `"Hi, " ++ name` String
    // concat migrated `+` → `++` (one byte), so every assert site's byte offset
    // shifted +1 off the pre-B2 recording. libc is retired (FS8), so the golden
    // is re-captured from the live freestanding run's raw `meta.stream` (its
    // envelope timestamps are now REAL, not the pre-MA3b 0 — harmless, the
    // event-level comparison drops the envelope).
    let libc_events = golden_events(include_bytes!("goldens/greeter_test_libc.meta"));
    assert_eq!(
        libc_events.len(),
        4,
        "the golden carries the full 4 records"
    );
    let free_events = read_meta_stream(&work_dir_for(&free_name).join(META_STREAM_FILE), 4);
    assert_eq!(
        normalize(&free_events),
        normalize(&libc_events),
        "the greeter's freestanding stream must equal the libc stream\n\
         libc: {libc_events:#?}\nfreestanding: {free_events:#?}"
    );

    // The reconciliation-by-name contract: the test passed under its NAME,
    // and both mock read-backs held with their real hint text.
    assert!(
        free_events.iter().any(|e| matches!(
            e,
            MetaEvent::TestPassed { test_name, .. } if test_name == "greet_uses_the_name"
        )),
        "`greet_uses_the_name` must emit TestPassed, got {free_events:#?}"
    );
    for hint in ["greets the given name", "greeting is logged at Info level"] {
        assert!(
            free_events.iter().any(|e| matches!(
                e,
                MetaEvent::AssertEvaluated { passed: true, hint: Some(h), .. } if h == hint
            )),
            "a passing AssertEvaluated with hint {hint:?} must be present"
        );
    }

    // MA3b: real envelope timestamps on the greeter stream too.
    assert_live_timestamps(&work_dir_for(&free_name).join(META_STREAM_FILE), 4);

    drop(free_guard);
}

/// Decode the raw stream at `path` and assert `expected` records whose
/// envelope timestamps are all nonzero and non-decreasing — the `MA3b` closure
/// of the FS6 "timestamp 0" residue (`Meta.ck`/`Test.ck` stamp `Time::now()`
/// at wire offset 4).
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

// -- stream normalization ------------------------------------------------------

/// The one declared difference between the libc and freestanding streams: the
/// assert site's `FileId` (a closure-composition artifact — different stdlib
/// dirs load different file counts before the app's). Every other field —
/// names, predicates, hints, byte offsets, pass/fail, the failed lists — must
/// match exactly, so only the file id is zeroed.
fn normalize(events: &[MetaEvent]) -> Vec<MetaEvent> {
    events
        .iter()
        .cloned()
        .map(|e| match e {
            MetaEvent::AssertEvaluated {
                actor,
                kind,
                predicate,
                passed,
                hint,
                mut site,
            } => {
                site.file = FileId(0);
                MetaEvent::AssertEvaluated {
                    actor,
                    kind,
                    predicate,
                    passed,
                    hint,
                    site,
                }
            }
            MetaEvent::TestFailed {
                actor,
                test_name,
                mut failed,
            } => {
                for f in &mut failed {
                    f.site.file = FileId(0);
                }
                MetaEvent::TestFailed {
                    actor,
                    test_name,
                    failed,
                }
            }
            other => other,
        })
        .collect()
}

// -- freestanding ELF assertions (mirrors freestanding_log_run.rs) ------------

/// Assert `binary` is a genuine freestanding static ELF: empty NEEDED, no
/// undefined symbols, no libc/`ck_rt` symbols, low KB.
fn assert_freestanding_elf(binary: &Path) {
    let dynamic = readelf_d(binary);
    assert!(
        !dynamic.contains("NEEDED"),
        "a freestanding static ELF must have no `NEEDED` entries; `readelf -d` was:\n{dynamic}"
    );
    let undefined = nm_undefined(binary);
    assert!(
        undefined.trim().is_empty(),
        "a freestanding binary must have no undefined symbols; `nm -u` was:\n{undefined}"
    );
    let symbols = nm_all(binary);
    for forbidden in FORBIDDEN_SYMBOLS {
        assert!(
            !symbols.contains(forbidden),
            "a freestanding binary must reference no `{forbidden}` symbol; `nm` contained it"
        );
    }
    let bytes = std::fs::metadata(binary).map_or(0, |m| m.len());
    assert!(
        bytes > 0 && bytes < 100_000,
        "a freestanding test binary reads as low KB (the libc twin is ~2.1 MB), got {bytes}"
    );
}

fn readelf_d(binary: &Path) -> String {
    let out = Command::new("readelf")
        .arg("-d")
        .arg(binary)
        .output()
        .expect("run `readelf -d`");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn nm_undefined(binary: &Path) -> String {
    let out = Command::new("nm")
        .arg("-u")
        .arg(binary)
        .output()
        .expect("run `nm -u`");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn nm_all(binary: &Path) -> String {
    let out = Command::new("nm").arg(binary).output().expect("run `nm`");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

// -- harness (mirrors freestanding_actor_events_run.rs) -----------------------

/// Poll the bind-mounted stream until `expected` records decode (or a generous
/// deadline elapses, returning what streamed so the equality assert fails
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

/// Decode a checked-in golden `.meta` recording (raw wire bytes) into its
/// event list — the retired libc lowering's stream, still decodable forever
/// against the one wire spec (`ck_wire`).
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

/// `ckc --container <shared> --work <name> test <app>` on the DEFAULT stdlib
/// path — no `--stdlib`, no `CK_STDLIB` (explicitly cleared): the compiled-in
/// default must resolve the live stdlib (FS8 flipped it).
fn run_ck_default_stdlib(name: &str, app: &Path) -> i32 {
    Command::new(ck_binary())
        .env_remove("CK_STDLIB")
        .args([
            "--container",
            ck_driver::container::TEST_CONTAINER,
            "--work",
            name,
            "test",
        ])
        .arg(app)
        .status()
        .expect("spawn the `ckc` binary")
        .code()
        .expect("`ckc` exited with a status code")
}

/// `ckc --container <shared> --work <name> test <app> --stdlib
/// <repo>/tests/corpus/<stdlib>`, returning the exit code.
fn run_ck(name: &str, app: &Path, stdlib: &str) -> i32 {
    let stdlib = repo_root().join("tests").join("corpus").join(stdlib);
    Command::new(ck_binary())
        .args([
            "--container",
            ck_driver::container::TEST_CONTAINER,
            "--work",
            name,
            "test",
        ])
        .arg(app)
        .arg("--stdlib")
        .arg(&stdlib)
        .status()
        .expect("spawn the `ckc` binary")
        .code()
        .expect("`ckc` exited with a status code")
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
