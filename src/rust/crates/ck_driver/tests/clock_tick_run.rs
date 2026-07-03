//! The **`MA3b` `Clock.ck`** gate (`plan.md` row 14c's second checkpoint): the
//! tick stone — a registered 30 ms tick delivers FOUR ordinary messages
//! through the pure-CkLang `Mailbox.ck` ring, `fn main` driving `Clock.ck`
//! directly (no scheduler exists yet — `MA3c` builds it ON this), the CPU
//! PARKED between ticks (`Time::sleep` → `nanosleep`(35); nothing spins), and
//! the tick count as the exit code.
//!
//! Three assertions carry the checkpoint:
//!
//! - **exit 4** — four genuine tick payloads drained FIFO from the mailbox
//!   (`corpus/clock_tick`: register "every 30 ms enqueue 7", `defer` the
//!   deregister — the tick-lifecycle law — then park / `check_due` / drain in
//!   a bounded `while<64>`).
//! - **freestanding** — the sibling-gate properties: empty `NEEDED`, empty
//!   `nm -u`, no libc/`ck_rt` symbols, low KB. The time pair rides the same
//!   inline syscall trampoline as every other leaf.
//! - **wall-clock ≥ N×interval (120 ms), measured around the container
//!   exec** — the parked-not-spinning proxy. Four 30 ms periods are REAL
//!   TIME: a burst delivery (a broken park) finishes in a few ms and lands
//!   FAR below the bound; the honest `docker exec` overhead (~tens of ms)
//!   only ADDS to the measured span, so only the LOWER bound is asserted —
//!   deliberate slack, per the checkpoint statement. The timed run re-execs
//!   the already-linked binary so compile time never pollutes the figure.
//!
//! Docker + host binutils are hard requirements, so this is not `#[ignore]`d;
//! a process-unique work name plus a `Drop` guard keep it parallel-safe.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

/// The fixture's registered tick count — `Main.ck` drains until four genuine
/// tick payloads arrived, then exits with the count.
const EXPECTED_TICKS: i32 = 4;

/// The fixture's tick interval (30 ms — `Clock::register(clock, 30000000, …)`).
const TICK_INTERVAL: Duration = Duration::from_millis(30);

/// Four 30 ms ticks through the CkLang `Clock.ck` timer queue: exit 4,
/// freestanding, and the run really TOOK ≥ 4×30 ms of wall clock (parked,
/// never burst).
#[test]
fn fn_main_accumulates_four_parked_ticks_through_the_cklang_clock() {
    let app_name = "clock_tick";
    let name = unique_name(&format!("ck-{app_name}"));
    let guard = Teardown::new(&name);
    let app = corpus_app(app_name);

    // (1) compile + first run through `ckc`: exit = the tick count.
    let (exit, stderr) = run_ck(&name, &app);
    assert_eq!(
        exit, EXPECTED_TICKS,
        "the tick stone's `-> Int` main should exit with its tick count \
         {EXPECTED_TICKS}; stderr was:\n{stderr}"
    );

    let binary = ck_driver::run::work_dir_for(&name).join(app_name);
    assert!(
        binary.is_file(),
        "the linked freestanding binary should exist at {}",
        binary.display()
    );

    // (2) freestanding: empty NEEDED, no undefined symbols, no libc/ck_rt
    // symbols, low KB — the sibling-gate pattern.
    let dynamic = readelf_d(&binary);
    assert!(
        !dynamic.contains("NEEDED"),
        "a freestanding static ELF must have no `NEEDED` entries; `readelf -d` was:\n{dynamic}"
    );
    let undefined = nm_undefined(&binary);
    assert!(
        undefined.trim().is_empty(),
        "a freestanding binary must have no undefined symbols; `nm -u` was:\n{undefined}"
    );
    let symbols = nm_all(&binary);
    for forbidden in ["ck_rt", "printf", "malloc", "__libc"] {
        assert!(
            !symbols.contains(forbidden),
            "a freestanding binary must reference no `{forbidden}` symbol; `nm` contained it"
        );
    }
    let size = std::fs::metadata(&binary).expect("binary metadata").len();
    assert!(
        size < 100 * 1024,
        "a freestanding tick-stone binary should be low KB, was {size} bytes"
    );

    // (3) the parked-not-spinning proxy: re-exec the linked binary inside the
    // shared container, timing EXACTLY the exec. The kernel must have slept
    // through four real 30 ms periods, so the wall clock cannot come in under
    // N×interval; exec overhead only adds. Only the lower bound is asserted.
    let floor = TICK_INTERVAL * u32::try_from(EXPECTED_TICKS).expect("small tick count");
    let start = Instant::now();
    let exit = exec_in_container(&name, app_name);
    let elapsed = start.elapsed();
    assert_eq!(
        exit, EXPECTED_TICKS,
        "the re-exec'd tick stone should exit {EXPECTED_TICKS} again"
    );
    assert!(
        elapsed >= floor,
        "four 30 ms ticks are REAL TIME — the run must take at least {floor:?} \
         of wall clock (parked between ticks, never a burst); took {elapsed:?}"
    );

    drop(guard);
}

// -- harness -----------------------------------------------------------------

/// `ckc --container <shared> --work <name> run <app> --stdlib <live>`,
/// returning `(exit_code, stderr)`.
fn run_ck(name: &str, app: &Path) -> (i32, String) {
    let stdlib = repo_root().join("tests").join("corpus").join("stdlib");
    let output = Command::new(ck_binary())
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
        .expect("spawn the `ckc` binary");
    (
        output
            .status
            .code()
            .expect("`ck` exited with a status code"),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// `docker exec` the already-linked binary at `/work/<name>/<bin>` in the
/// shared test container (the same exec `ckc run` issues), returning its exit
/// code — the timed re-run that keeps compile time out of the wall-clock
/// figure.
fn exec_in_container(name: &str, bin: &str) -> i32 {
    let workdir = format!("/work/{name}");
    let binary = format!("/work/{name}/{bin}");
    let status = Command::new("docker")
        .args([
            "exec",
            "-w",
            &workdir,
            ck_driver::container::TEST_CONTAINER,
            &binary,
        ])
        .status()
        .expect("spawn `docker exec`");
    status.code().expect("the exec'd binary exited with a code")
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
