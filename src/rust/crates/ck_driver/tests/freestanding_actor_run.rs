//! The **`FS7a`** gate (`stdlib.md` §8, plan.md §3 row 10): a trivial actor runs
//! **freestanding**, its whole single-actor lifecycle driven by the CkLang
//! `stdlib::Supervisor` — spawn → run → despawn with the arena installed then
//! reclaimed, and **no** `ck_rt_run_actor` anywhere.
//!
//! The compiler hoists the `spawn` body as an ordinary emitted behavior fn and
//! the synthetic `ck_entry` calls `Supervisor::run(FuncAddr(behavior))`;
//! `run()` — real lowered CkLang — installs the arena (`Arena::install`, one
//! `mmap`), adopts it into the current-arena cell, calls the behavior through
//! LC7's `CallIndirect`, then (via `defer`, so the crash path reclaims too)
//! evicts the cell and releases the region wholesale (`Memory::os_release`,
//! one `munmap`).
//!
//! What each assertion proves:
//!
//! - **exact stdout + exit 0** — the behavior RAN through the indirect call,
//!   and its runtime concat allocated out of the arena `run()` installed
//!   (install/adopt provably preceded the behavior); exit 0 further proves
//!   `run()`'s straight-line teardown (evict + `munmap`) executed after the
//!   dispatch — the release is between the dispatch that printed and the
//!   return that produced the exit code.
//! - **the `munmap` syscall is in the emitted `run()`** — the disassembly
//!   carries the immediate `$0xb` (Linux `munmap`) loaded into the syscall
//!   number register beside `mmap`'s `$0x9`, so the reclaim is genuinely
//!   compiled in, not assumed.
//! - **the freestanding ELF properties** — empty `NEEDED`, empty `nm -u`, no
//!   libc / `ck_rt` symbols (`ck_rt_run_actor` is OFF this path), the
//!   current-arena cell present, low KB.
//!
//! Since `FS7b` the run ALSO emits the full 5-event lifecycle + arena stream
//! through the lowered `Meta.ck` — gated field-by-field (and shape-diffed
//! against the libc actor) by the sibling `freestanding_actor_events_run.rs`;
//! this file keeps gating the program-substrate half.
//!
//! Docker + host binutils (`readelf`, `nm`, `objdump`) are hard requirements,
//! so this is not `#[ignore]`d; a process-unique work dir plus a `Drop` guard
//! keep it parallel-safe and leak-free.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};

/// The exact bytes the behavior prints: a RUNTIME concat (`"actor " + "ran\n"`),
/// so the bytes prove an arena allocation worked inside the behavior.
const EXPECTED_STDOUT: &[u8] = b"actor ran\n";

/// Linux x86-64 syscall numbers, as the disassembly immediates the emitted
/// `Arena::install` / `Supervisor::run` load into the syscall-number register.
const MMAP_IMMEDIATE: &str = "$0x9,";
const MUNMAP_IMMEDIATE: &str = "$0xb,";

/// A trivial actor's spawn body runs freestanding via `Supervisor.ck`: correct
/// stdout, exit 0, the arena install/reclaim protocol compiled in, and the
/// freestanding ELF properties (no `ck_rt`, empty NEEDED, `nm -u` empty).
#[test]
fn actor_spawn_runs_freestanding_via_the_cklang_supervisor() {
    let name = unique_name("ck-freestanding-actor");
    let guard = Teardown::new(&name);
    let app = corpus_app("freestanding_actor");

    let (exit, stdout) = run_ck_capture(&name, &app);

    // (1) exact stdout — the behavior ran through the CallIndirect dispatch and
    // its runtime concat allocated out of the supervisor-installed arena.
    assert_eq!(
        stdout.as_slice(),
        EXPECTED_STDOUT,
        "freestanding actor stdout should be the behavior's concatenated bytes (got {:?})",
        String::from_utf8_lossy(&stdout)
    );
    // (2) exit 0 — run() returned through its defers (evict + release): the
    // whole spawn → run → despawn protocol completed.
    assert_eq!(exit, 0, "the freestanding actor should run and exit 0");

    let binary = ck_driver::run::work_dir_for(&name).join("freestanding_actor");
    assert!(
        binary.is_file(),
        "the linked freestanding binary should exist at {}",
        binary.display()
    );

    // (3) the arena protocol is compiled in: the mmap (install) AND munmap
    // (wholesale release) syscall numbers are loaded in the disassembly. The
    // munmap sits on run()'s straight-line path between the dispatch that
    // printed and the return that exited 0, so (1)+(2) prove it executed.
    let disasm = objdump(&binary);
    assert!(
        disasm.contains(MMAP_IMMEDIATE),
        "the emitted Arena::install should load the mmap syscall number (9)"
    );
    assert!(
        disasm.contains(MUNMAP_IMMEDIATE),
        "the emitted Supervisor::run should load the munmap syscall number (11) — the wholesale release"
    );

    // (4) empty NEEDED — no dynamic dependency.
    let dynamic = readelf_d(&binary);
    assert!(
        !dynamic.contains("NEEDED"),
        "a freestanding static ELF must have no `NEEDED` entries; `readelf -d` was:\n{dynamic}"
    );

    // (5) no undefined symbols — every reference (incl. `ck_syscall`) resolved.
    let undefined = nm_undefined(&binary);
    assert!(
        undefined.trim().is_empty(),
        "a freestanding binary must have no undefined symbols; `nm -u` was:\n{undefined}"
    );

    // (6) no libc / `ck_rt` symbols — `ck_rt_run_actor` is genuinely gone from
    // this path: the supervisor in this binary is the lowered CkLang unit.
    let symbols = nm_all(&binary);
    for forbidden in ["ck_rt", "printf", "malloc", "__libc"] {
        assert!(
            !symbols.contains(forbidden),
            "a freestanding binary must reference no `{forbidden}` symbol; `nm` contained it"
        );
    }
    // The current-arena cell IS expected — Supervisor::run adopts into it.
    assert!(
        symbols.contains("ck_arena_cell"),
        "the freestanding actor should carry the current-arena cell; `nm` was:\n{symbols}"
    );

    // (7) low KB — nothing like the ~2.1 MB libc actor (observed: 9 592 bytes).
    let size = std::fs::metadata(&binary).expect("binary metadata").len();
    assert!(
        size < 100 * 1024,
        "a freestanding actor binary should be low KB, was {size} bytes"
    );

    drop(guard);
}

/// The crash exit code (`ck_codegen::raise::CRASH_EXIT`).
const CRASH_EXIT: i32 = 101;

/// The freestanding crash boundary, pinned: an actor whose behavior raises
/// with no `trap`, run freestanding through `Supervisor.ck`, crashes at the
/// entry boundary — stderr carries `<error>: <hint>`, exit 101, empty stdout.
/// `run()`'s `defer`red teardown runs on this path too — the propagation walk
/// executes it before the dummy return reaches the boundary — and since
/// `FS7b` that teardown ALSO emits the crash event stream, gated by the
/// sibling `freestanding_actor_events_run.rs` (the libc twin stays gated by
/// `raise_crash_run.rs` against `stdlib_old`).
#[test]
fn actor_crash_reports_on_stderr_and_exits_101_freestanding() {
    let name = unique_name("ck-freestanding-actor-crash");
    let guard = Teardown::new(&name);
    let app = corpus_app("raise_crash");

    let output = run_ck_output(&name, &app);

    assert_eq!(
        output.status.code(),
        Some(CRASH_EXIT),
        "an untrapped raise must exit {CRASH_EXIT}; 0 means the crash was swallowed"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("CrashErr::Boom: the behavior crashed on purpose"),
        "the freestanding boundary reports `<error>: <hint>` on stderr; got:\n{stderr}"
    );
    assert!(
        output.stdout.is_empty(),
        "the raise broke the stack — nothing may print"
    );

    drop(guard);
}

// -- harness -----------------------------------------------------------------

/// `ckc --container <name> run <app> --stdlib <repo>/tests/corpus/stdlib`,
/// capturing stdout and returning `(exit_code, stdout_bytes)`. `FS7a` resolves
/// against the **live** freestanding stdlib (which ships `Supervisor.ck` +
/// `Arena.ck`) — the explicit opt-in; the default `stdlib_old` actor path
/// stays libc + `ck_rt` with its full event stream.
fn run_ck_capture(name: &str, app: &Path) -> (i32, Vec<u8>) {
    let output = run_ck_output(name, app);
    (
        output
            .status
            .code()
            .expect("`ck` exited with a status code"),
        output.stdout,
    )
}

/// The raw `ckc run` [`std::process::Output`] against the live stdlib —
/// stderr carries both the compiler's progress narration and the program's
/// own stderr (`docker exec` forwards it), so crash-report assertions scan it.
fn run_ck_output(name: &str, app: &Path) -> std::process::Output {
    let stdlib = repo_root().join("tests").join("corpus").join("stdlib");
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

/// `objdump -d <binary>` output (the disassembly the syscall-immediate
/// assertions scan). Requires host binutils.
fn objdump(binary: &Path) -> String {
    let out = Command::new("objdump")
        .arg("-d")
        .arg(binary)
        .output()
        .expect("spawn `objdump`");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// `readelf -d <binary>` output (the dynamic section; empty NEEDED is the FS
/// property). Requires host binutils.
fn readelf_d(binary: &Path) -> String {
    let out = Command::new("readelf")
        .arg("-d")
        .arg(binary)
        .output()
        .expect("spawn `readelf`");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// `nm -u <binary>` output (undefined symbols; empty is the FS property).
fn nm_undefined(binary: &Path) -> String {
    let out = Command::new("nm")
        .arg("-u")
        .arg(binary)
        .output()
        .expect("spawn `nm -u`");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// `nm <binary>` output (all symbols; scanned for forbidden libc/`ck_rt` names).
fn nm_all(binary: &Path) -> String {
    let out = Command::new("nm").arg(binary).output().expect("spawn `nm`");
    String::from_utf8_lossy(&out.stdout).into_owned()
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
        let _ = std::fs::remove_dir_all(ck_driver::run::work_dir_for(&self.name));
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

/// Build (once) and locate the `ckc` binary plus its floor library / crt object,
/// returning the binary's path.
fn ck_binary() -> PathBuf {
    static BUILD: Once = Once::new();
    BUILD.call_once(|| {
        let workspace = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .expect("workspace root from ck_driver manifest dir")
            .to_path_buf();
        let ok = Command::new(env!("CARGO"))
            .args(["build", "-p", "ckc", "-p", "ck_rt"])
            .current_dir(&workspace)
            .status()
            .is_ok_and(|s| s.success());
        assert!(ok, "failed to build the `ckc` binary and floor library");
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
