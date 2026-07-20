//! The **`ttt_selfplay` gate** — the 100%-SELF-PLAY tic-tac-toe stone: an agent
//! learns game-theoretically OPTIMAL play from its own games via deterministic
//! integer tabular negamax Q-learning (alpha = 1, gamma = 1), with NO oracle in
//! the learning loop. The retrograde solver is the evaluation JUDGE ONLY — it
//! grades the learned policy and drives the perfect audit opponent, never a
//! Q-update (the oracle firewall). The explorer is EXPLORING STARTS: every
//! reachable (state, move) pair roots one self-play game each sweep (ascending
//! code/cell, greedy continuation, backward negamax) — 5 sweeps = 80835 games.
//!
//! The stone (`corpus/ttt_selfplay`) carries the SP-1..SP-6 proof as a
//! first-failure-wins exit chain in `Main.ck`: convergence (outcome-optimal on
//! all 4520 reachable states), never-loses (draws vs perfect, 0 avoidable
//! losses), beats-random (0 losses over 20000 games), determinism (two training
//! runs byte-identical + fixed FNV hashes), closed cost (221047 updates == plies,
//! sweep curve 4015,4427,4506,4520,4520), and the value law (every Q entry in
//! {-1,0,+1}) — all held -> **exit 42**. This gate asserts that exit, the
//! freestanding sibling-gate properties, and the exact 17-word `selfplay.results`
//! (byte-comparable across invocations — the DV proof a float pipeline cannot
//! give). The whole run (5+5 self-play sweeps + the audits) is compiled Cranelift
//! integer work over ~3.3 MB of mmap'd region, ~1 s of container CPU.
//!
//! Docker + host binutils are hard requirements, so this is not `#[ignore]`d; a
//! process-unique work name plus a `Drop` guard keep it parallel-safe.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};

/// The stone's success exit — reachable only when SP-1..SP-6 all held.
const PROOF_EXIT: i32 = 42;

/// The 17 deterministic `selfplay.results` words (design.md §10 / digest.json).
/// Word 16 (the full-table FNV hash) exceeds `i64::MAX`; its two's-complement i64
/// form is the same 64-bit pattern as the unsigned `17741627417868873681`.
const EXPECTED_WORDS: [i64; 17] = [
    80_835,                    // [0] game budget = 5 * 16167
    4_520,                     // [1] reachable non-terminal states
    4_520,                     // [2] outcome-optimal count (vs the JUDGE)
    221_047,                   // [3] total Q-updates
    221_047,                   // [4] total plies
    12_994,                    // [5] (s,a) nonzero coverage
    16_167,                    // [6] (s,a) domain
    0,                         // [7] vs-perfect empty, agent = X (draw)
    0,                         // [8] vs-perfect empty, agent = O (draw)
    4_520,                     // [9] vs-perfect all-states realized == optimal
    0,                         // [10] vs-perfect avoidable losses
    632,                       // [11] vs-perfect forced losses (already-lost states)
    18_043,                    // [12] vs-random wins
    1_957,                     // [13] vs-random draws
    0,                         // [14] vs-random losses
    4_059_275_760_441_932_967, // [15] Q hash (reachable rows, FNV-1a)
    -705_116_655_840_677_935,  // [16] Q hash (full table) == 17741627417868873681 unsigned
];

/// The self-play stone: compile + run through `ckc` (exit = the SP proof chain),
/// the freestanding sibling-gate properties, and the exact 17-word results file.
#[test]
fn ttt_selfplay_learns_optimal_from_self_play_and_emits_the_deterministic_results() {
    let app_name = "ttt_selfplay";
    let name = unique_name(&format!("ck-{app_name}"));
    let guard = Teardown::new(&name);
    let app = corpus_app(app_name);

    // (1) compile + run: exit = the SP-1..SP-6 verdict.
    let (exit, stderr) = run_ck(&name, &app);
    assert_eq!(
        exit, PROOF_EXIT,
        "the ttt_selfplay stone's `-> Int` main should exit {PROOF_EXIT} (SP-1..SP-6 \
         all held: converges to optimal, never loses, beats random, deterministic, \
         closed cost, value law); stderr was:\n{stderr}"
    );

    let workdir = ck_driver::run::work_dir_for(&name);
    let binary = workdir.join(app_name);
    assert!(
        binary.is_file(),
        "the linked freestanding binary should exist at {}",
        binary.display()
    );

    // (2) freestanding: empty NEEDED, no undefined symbols, no libc/ck_rt symbols.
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

    // (3) the DV proof: the emitted `selfplay.results` is the exact 17-word vector.
    let words = read_results_words(&workdir);
    assert_eq!(
        words.len(),
        EXPECTED_WORDS.len(),
        "selfplay.results should be {} words (136 bytes), was {} words",
        EXPECTED_WORDS.len(),
        words.len()
    );
    for (i, (got, want)) in words.iter().zip(EXPECTED_WORDS.iter()).enumerate() {
        assert_eq!(
            got, want,
            "selfplay.results word {i} should be {want} (as i64), was {got}"
        );
    }

    drop(guard);
}

// -- harness -----------------------------------------------------------------

/// Read the container-written `selfplay.results` (17 little-endian i64 words) from
/// the run's bind-mounted work dir.
fn read_results_words(workdir: &Path) -> Vec<i64> {
    let path = workdir.join("selfplay.results");
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    bytes
        .chunks_exact(8)
        .map(|c| i64::from_le_bytes(c.try_into().expect("8-byte word")))
        .collect()
}

/// `ckc --container <shared> --work <name> run <app> --stdlib <live>`, returning
/// `(exit_code, stderr)`.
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

/// `readelf -d <binary>` output (the dynamic section). Requires host binutils.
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
