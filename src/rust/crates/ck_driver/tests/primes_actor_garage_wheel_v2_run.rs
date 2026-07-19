//! The **abstraction-toll drag-race gate** — the refactor sibling of
//! `primes_actor_garage_wheel_v1_run` (`corpus/primes_actor_garage_wheel_v2`).
//! Same actor host, same recycled-region chassis, same wheel-30 ALGORITHM
//! (one bit per residue of {1,7,11,13,17,19,23,29} mod 30, sieving from
//! f = 7, `/30`/`%30` via multiply-shift, the wheel's shape as DATA in a
//! table region), same per-pass 78,498 validator; the difference under test
//! is the EXPRESSION: v1's hand-flattened scalar blocks become the language's
//! own abstractions on every cold path — the magic divide named ONCE
//! (`wheel_byte`), the byte/residue split a record-returning fn (`Slot`),
//! each strike class grouped setup-by-helpers and crossing into the epilogue
//! (`drain`) as a `Strike` record param, the primality probe answering in a
//! sum type (`Candidacy::Live/Struck`), the count walk calling `pop_bits`
//! instead of inlining the SWAR ladder twice. Records cross fn boundaries by
//! value (the `record_fn_cross` law; a 3-word record fits the param
//! registers but NOT the 2-register multi-value return — this entry found
//! that limit), variants as one tag word (`match_variant`), narrow ints at
//! their real width (`u8_fn_cross`/`int_convert`) — all pure CkLang over
//! existing leaves, zero compiler change. v0 does not inline user fns, so
//! the hot loop's 8 RMWs stay INLINE as the one measured break-the-glass
//! (all-helpers measured ×0.26 of v1; the final shape ×0.87 — the ~12% toll
//! of ~20k cold helper calls per pass, the standing measure of what an
//! inliner would buy back). The reported line is v1's, verbatim — same
//! algorithm class, honestly tagged:
//!
//! ```text
//! cklang;<passes>;<seconds>;1;algorithm=wheel,faithful=yes,bits=1
//! ```
//!
//! The assertions are the garage gate's, verbatim: exit 0 (crash-or-clean —
//! every pass agreed on pi(10^6) = 78,498, with 2, 3, 5 counted back in), the
//! drag-race line with its fixed prefix and `algorithm=wheel` suffix, a
//! positive pass count, an elapsed of ≥ 5.0 s, and the freestanding
//! sibling-gate properties. The 5-second race IS the run, so there is no
//! separate timed re-exec.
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
/// honest class tag (2/3/5 are baked into the wheel, never struck), `bits=1`
/// the bit-per-wheel-candidate flag storage — terminated by a newline.
const LINE_SUFFIX: &str = ";1;algorithm=wheel,faithful=yes,bits=1\n";

/// The race window floor: the app deadlines at `start + 5,000,000,000` ns, so
/// the reported elapsed seconds cannot be below this.
const RACE_SECONDS_FLOOR: f64 = 5.0;

/// The actor races verified wheel-30 sieve passes — the v1 walk re-expressed
/// through records (`Slot`/`Strike`), named helper fns, and a sum-type probe
/// (`Candidacy`) — for ≥ 5 s, then reports the drag-race line: exit 0
/// (crash-or-clean, every pass counted 78,498), a well-formed
/// `cklang;<passes>;<seconds>;1;…algorithm=wheel…` line with a positive score
/// and ≥ 5.0 s elapsed, freestanding.
#[test]
#[ignore = "slow garage tier (~5 s docker race) — owner decision 2026-07-18; run via ./scripts/test.sh --garage"]
fn actor_races_five_seconds_on_wheel30_records_and_reports_a_wellformed_drag_race_line() {
    let app_name = "primes_actor_garage_wheel_v2";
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
    println!("primes_actor_garage_wheel_v2 binary: {size} bytes");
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
