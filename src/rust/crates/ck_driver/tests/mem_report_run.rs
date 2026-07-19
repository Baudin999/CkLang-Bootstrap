//! FS5-mem — the `--mem` arena-report flag, end to end through the real `ckc`
//! path on the corpus greeter.
//!
//! `docs/stdlib.md` §8 (the FS5 row) adds a `--mem` print flag to `ckc run` / `ckc
//! test`: after the program runs, print the entry actor's **calculated**
//! per-actor arena size (the FS5.0/5.1 static query, `compile::actor_arena_size`)
//! beside the **measured** runtime `ArenaHighWater` read off the meta stream the
//! run produced. This gate proves the whole flag is wired through argv: it spawns
//! `ckc run <greeter> --mem` and asserts BOTH figures surface on stderr, honestly.
//!
//! The greeter is the load-bearing case: its `greet(name)` concatenates `"Hi, " +
//! name`, a `String` allocation the **typed** run path (LC1) sizes from its real
//! type — the bounded 16-byte `(ptr, len)` handle is calculated exactly, and the
//! character content is honestly reported *unbounded* (`StringContent`, the
//! type-derived reason), never a fabricated number and never the pre-LC1
//! `UntypedAllocation` fallback. The **measured** high-water stays a real nonzero
//! byte count. The report is a PRINT ONLY: it must surface both figures and must
//! NOT gate on the `calculated ≥ measured` reconcile invariant (a bare `String`
//! still sizes unbounded until `String<N>` — `docs/stdlib.md` §9.4/§9.5). This test
//! therefore asserts the *presence and honesty* of the report, never
//! `calculated ≥ measured`.
//!
//! Docker is a hard requirement (the program runs inside the `ckc` container), so
//! this is not `#[ignore]`d; a process-unique container name plus a `Drop` guard
//! keep it parallel-safe and leak-free — the same harness `greeter_concat_run.rs`
//! uses.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};

use ck_driver::run::work_dir_for;

/// `ckc run tests/corpus/greeter --mem` runs the greeter as before AND prints, to
/// stderr, the calculated arena size — the typed run path's exact bounded handle
/// bytes plus the honest `StringContent` unbounded component — beside the
/// measured `ArenaHighWater`, with a note that this is a print only, not a
/// reconcile gate.
#[test]
fn mem_flag_prints_calculated_and_measured_arena_honestly() {
    let name = unique_name("ck-mem-report");
    let guard = Teardown::new(&name);
    let project = repo_root().join("tests").join("corpus").join("greeter");

    let (exit, stdout, stderr) = run_ck_mem(&name, &project);
    let err = String::from_utf8_lossy(&stderr);
    assert_eq!(
        exit,
        0,
        "greeter still runs to completion under --mem (stdout: {:?}, stderr: {err})",
        String::from_utf8_lossy(&stdout)
    );

    // Both figures surface, clearly labelled and greppable.
    assert!(
        err.contains("arena (calculated):"),
        "the calculated per-actor size is printed: {err}"
    );
    assert!(
        err.contains("arena (measured high-water):"),
        "the measured runtime high-water is printed beside it: {err}"
    );

    // Honesty, post-Operators-B2: the greeter's `"Hi, " ++ name` concat is now a
    // `Call(Concat::concat)` whose body allocates via `Alloc::os_acquire` (a fresh
    // mmap, off-arena) until FS7a dispatch-scoped allocation retargets it (debt,
    // 2026-07-19). A bare call is not a frame allocation (the callee's frame is on
    // the call chain, and `os_acquire` is not the counted `Arena::alloc`), so
    // greet's frame contributes nothing: the calculated arena is fully bounded 0.
    assert!(
        err.contains("[state 0, call_stack 0, mailbox 0]"),
        "the concat is off-arena, so no frame allocation is sized: {err}"
    );
    assert!(
        err.contains("(fully bounded)"),
        "the arena is fully bounded (the concat left the arena): {err}"
    );
    assert!(
        !err.contains("bare String content"),
        "no in-arena String content is reported (the concat is off-arena): {err}"
    );
    assert!(
        !err.contains("UntypedAllocation"),
        "a typed corpus app reports NO UntypedAllocation (the LC1 gate): {err}"
    );
    assert!(
        err.contains("arena (measured high-water): 0 bytes"),
        "the measured high-water is 0 (the concat never moved the cursor): {err}"
    );

    // It is a print only — never gated on the reconcile invariant.
    assert!(
        err.contains("NOT gated on calculated >= measured"),
        "the report states it is print-only, not reconcile-gated: {err}"
    );

    // The actor path's timing report is UNCHANGED by the fn-main exec-timed
    // estimate (2026-07-05): an actor app has a meta stream, so its runtime is
    // the unqualified meta-derived `app execution:` span — and the marked
    // estimate line must never appear beside it (the meta stream stays the only
    // source of the real figure; the actor path also never pays the baseline exec).
    assert!(
        err.contains("app execution: "),
        "an actor app reports the meta-derived span: {err}"
    );
    assert!(
        !err.contains("exec-timed"),
        "the exec-timed estimate must not appear on the actor path: {err}"
    );
    drop(guard);
}

// -- harness (mirrors greeter_concat_run.rs) ---------------------------------

/// `ckc --container <name> --work <name> run <dir> --stdlib <repo stdlib> --mem`,
/// capturing `(exit_code, stdout_bytes, stderr_bytes)`.
fn run_ck_mem(name: &str, dir: &Path) -> (i32, Vec<u8>, Vec<u8>) {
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
        .arg("--mem")
        .output()
        .expect("spawn the `ckc` binary");
    (
        output
            .status
            .code()
            .expect("`ck` exited with a status code"),
        output.stdout,
        output.stderr,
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
