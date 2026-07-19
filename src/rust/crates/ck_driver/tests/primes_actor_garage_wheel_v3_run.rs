//! The **wheel-30030 drag-race gate** — the bigger-wheel sibling of
//! `primes_actor_garage_wheel_v1_run` (`corpus/primes_actor_garage_wheel_v3`).
//! Same actor host, same recycled-region chassis, same per-pass 78,498
//! validator; the ALGORITHM grows the wheel from 2·3·5 to 2·3·5·7·11·13:
//! the flag region covers all odd numbers (one bit per odd candidate,
//! 62,528 bytes of whole words), the wheel's 5,760 half-gaps are COMPUTED
//! at setup in pure CkLang (a 30,030-byte scratch marks the odd multiples
//! of 3..13, a branchless walk collects the gaps, the scratch is released
//! before the race) and doubled so the strike walk never wraps, and a
//! factor's strike walk runs FOUR interleaved chains advanced by a
//! 4-step-sum stride table — the register file's width, found by measured
//! descent (the 8-chain body spills; the whole story is the corpus entry's
//! header). Setup raises unless exactly 5,760 gaps emerged; every pass
//! still raises unless it counts exactly pi(10^6). All pure CkLang over
//! existing leaves, zero compiler change. The reported line is v1's,
//! verbatim — a bigger wheel is still the same honest class tag:
//!
//! ```text
//! cklang;<passes>;<seconds>;1;algorithm=wheel,faithful=yes,bits=1
//! ```
//!
//! The assertions are the garage gate's, verbatim: exit 0 (crash-or-clean —
//! every pass agreed on pi(10^6) = 78,498, with 2, 3, 5, 7, 11, 13 counted
//! back in), the drag-race line with its fixed prefix and `algorithm=wheel`
//! suffix, a positive pass count, an elapsed of ≥ 5.0 s, and the
//! freestanding sibling-gate properties. The 5-second race IS the run, so
//! there is no separate timed re-exec.
//!
//! Docker + host binutils are hard requirements, and the ~5 s race makes this
//! the SLOW garage tier: `#[ignore]`d out of the default suite by owner
//! decision (2026-07-18, manual-only garage tier — the races run only via
//! `./scripts/test.sh --garage`, no automatic layer). A process-unique work
//! name plus a `Drop` guard keep it parallel-safe.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};

/// The clean-run exit: every pass's `want_count` guard held (no `SieveBroken`).
const CLEAN_EXIT: i32 = 0;

/// The fixed head of the drag-race line (label + separator).
const LINE_PREFIX: &str = "cklang;";

/// The fixed tail: thread count and the tag set — `algorithm=wheel` is the
/// honest class tag (2/3/5/7/11/13 are baked into the wheel, never struck),
/// `bits=1` the bit-per-odd-candidate flag storage — terminated by a newline.
const LINE_SUFFIX: &str = ";1;algorithm=wheel,faithful=yes,bits=1\n";

/// The race window floor: the app deadlines at `start + 5,000,000,000` ns, so
/// the reported elapsed seconds cannot be below this.
const RACE_SECONDS_FLOOR: f64 = 5.0;

/// Gate 2 — the **runtime floor** (owner mandate, 2026-07-19): the wheel-30030
/// stone must never again regress into the operators-B2 class, where every
/// glyph operator compiled to a real `Call` onto its one-instruction Prelude
/// impl fn instead of inlining. Calibration: a healthy P-core races ≈55k
/// passes/5s (commit 02eaf8e, post-repair); a healthy E-core is estimated
/// ≈24k; the B2-regressed shape measured ≈10.2k. 12,000 sits above the
/// regressed state and comfortably below the slowest healthy core, so it
/// catches the ≥3.5x regression class (55k/12k, or 24k/12k on the E-core
/// estimate) on any core without flaking on ordinary host-load variance. See
/// also the deterministic, host-independent sibling gate,
/// `primes_actor_garage_wheel_v3_call_ceiling.rs` (call-count ceiling 135),
/// which catches the same regression class without depending on wall-clock
/// throughput at all.
const PASSES_FLOOR: u64 = 12_000;

/// The actor computes the 30,030-wheel's shape at setup (5,760 half-gaps,
/// shape-guarded), then races verified wheel-30030 sieve passes — four
/// interleaved strike chains over the odd-candidate bitmap — for ≥ 5 s, then
/// reports the drag-race line: exit 0 (crash-or-clean, every pass counted
/// 78,498), a well-formed `cklang;<passes>;<seconds>;1;…algorithm=wheel…`
/// line with a positive score and ≥ 5.0 s elapsed, freestanding.
#[test]
#[ignore = "slow garage tier (~5 s docker race) — owner decision 2026-07-18; run via ./scripts/test.sh --garage"]
fn actor_races_five_seconds_on_wheel30030_and_reports_a_wellformed_drag_race_line() {
    let app_name = "primes_actor_garage_wheel_v3";
    let name = unique_name(&format!("ck-{app_name}"));
    let guard = Teardown::new(&name);
    let app = corpus_app(app_name);

    // (1) compile + run through `ckc` (this IS the ~5 s race): crash-or-clean —
    // exit 0 means every pass's `want_count` held (a wrong count raises, 101).
    let (exit, stdout, stderr) = run_ck(&name, &app);
    assert_eq!(
        exit, CLEAN_EXIT,
        "the race is crash-or-clean: exit {CLEAN_EXIT} means every pass counted \
         exactly 78,498 primes (a wrong count raises `SieveBroken::Count`, exit \
         101). stderr was:\n{stderr}"
    );

    // (2) the drag-race line on stdout: fixed prefix + suffix, a positive pass
    // count, and an elapsed of ≥ 5.0 s (the app's deadline is unreachable
    // earlier).
    assert_drag_race_line(&stdout);

    // (3) freestanding: empty NEEDED, no undefined symbols, no libc/ck_rt
    // symbols, low KB — the sibling-gate pattern.
    let binary = ck_driver::run::work_dir_for(&name).join(app_name);
    assert!(
        binary.is_file(),
        "the linked freestanding binary should exist at {}",
        binary.display()
    );
    assert_freestanding(&binary);

    drop(guard);
}

// -- assertions --------------------------------------------------------------

/// Parse and check the single drag-race line: `cklang;<passes>;<seconds>;1;…`.
fn assert_drag_race_line(stdout: &str) {
    assert!(
        stdout.starts_with(LINE_PREFIX),
        "the drag-race line must start with `{LINE_PREFIX}`; stdout was:\n{stdout}"
    );
    assert!(
        stdout.ends_with(LINE_SUFFIX),
        "the drag-race line must end with `{}`; stdout was:\n{stdout}",
        LINE_SUFFIX.trim_end()
    );
    let body = &stdout[LINE_PREFIX.len()..stdout.len() - LINE_SUFFIX.len()];
    let (passes_str, seconds_str) = body.split_once(';').unwrap_or_else(|| {
        panic!("expected `<passes>;<seconds>` between the fixed ends, got `{body}`")
    });
    let passes: u64 = passes_str
        .parse()
        .unwrap_or_else(|e| panic!("`<passes>` must be an integer, got `{passes_str}`: {e}"));
    assert!(
        passes > 0,
        "the score must be a positive pass count (at least one full sieve \
         finished in the window), got {passes}"
    );
    // Gate 2 — the runtime floor (owner mandate, 2026-07-19): see
    // `PASSES_FLOOR`'s doc for the calibration (healthy P-core ~55k, healthy
    // E-core estimated ~24k, the B2-regressed state ~10k). A pass count below
    // this is the >=3.5x regression class operators-B2 caused, on any core.
    assert!(
        passes >= PASSES_FLOOR,
        "wheel_v3's throughput regressed: {passes} passes/5s, floor is \
         {PASSES_FLOOR} (calibration: healthy P-core ~55k, healthy E-core \
         estimated ~24k, the operators-B2-regressed state ~10.2k — this floor \
         catches the >=3.5x regression class on any core). See also the \
         deterministic call-count ceiling gate, \
         `primes_actor_garage_wheel_v3_call_ceiling.rs`."
    );
    let seconds: f64 = seconds_str
        .parse()
        .unwrap_or_else(|e| panic!("`<seconds>` must be a decimal, got `{seconds_str}`: {e}"));
    assert!(
        seconds >= RACE_SECONDS_FLOOR,
        "the race runs to a `start + 5,000,000,000` ns deadline, so the reported \
         elapsed must be at least {RACE_SECONDS_FLOOR} s, got {seconds}"
    );
}

/// The freestanding acceptance properties: empty NEEDED, no undefined symbols,
/// no libc/`ck_rt` symbols, low KB (size printed for the record).
fn assert_freestanding(binary: &Path) {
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
    println!("primes_actor_garage_wheel_v3 binary: {size} bytes");
    assert!(
        size < 100 * 1024,
        "a freestanding drag-race binary should be low KB, was {size} bytes"
    );
}

// -- harness -----------------------------------------------------------------

/// `ckc --container <shared> --work <name> run <app> --stdlib <live>`,
/// returning `(exit_code, stdout, stderr)` — the app's drag-race line arrives
/// on stdout while `ckc`'s own diagnostics go to stderr.
fn run_ck(name: &str, app: &Path) -> (i32, String, String) {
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
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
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
