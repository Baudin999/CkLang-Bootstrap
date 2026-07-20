//! The **interactive TUI** runtime gate (the ml-challenges capstone): a scripted
//! game is PIPED through `ckc run --interactive` and the app's stdout is
//! golden-checked. This is the automated, no-TTY proof that the driver's new
//! `--interactive` stdin plumbing (docker exec `-i` + inherited stdin, owner
//! decision 2026-07-20) actually delivers keystrokes to the container app's
//! `Floor::read_bytes(0, …)` leaf — and that the 100%-CkLang TUI renders the board,
//! reads digits 1-9, and plays the SELF-PLAY-LEARNED policy (the tabular negamax
//! Q-learning end-boss: 5 exploring-starts self-play sweeps at startup → argmax over
//! legal cells of the learned Q-row, `greedy_move(q, board, code)`).
//!
//! The opponent is now PERFECT (it never loses; a human draws at best), so the golden
//! is a DRAWN game. The scripted human (X) plays the optimal line `5 9 2 4 7` (center,
//! opposite corner, block, fork-side, fill) — every AI reply is forced and
//! deterministic (the Q-table converges to the same table every run, the argmax is
//! deterministic, the input is fixed), so the final rendered board and result string
//! are a stable golden. The AI (O) BLOCKS X's threats and the board fills to a draw,
//! exercising the same `has_line`/full-board terminal check the agent learned from.
//!
//! Docker is a hard requirement (the app runs in the shared Alpine container), so
//! this is not `#[ignore]`d; a process-unique work name plus a `Drop` guard keep it
//! parallel-safe and leak-free. The piped stdin means no TTY is needed, so the
//! interactive app is gate-able in `cargo test`.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};

/// The scripted human (X) move sequence — digit-per-line, fed on stdin. The optimal
/// drawing line vs the perfect self-play AI (O): center, opposite corner, block,
/// fork side, last fill.
const SCRIPT: &str = "5\n9\n2\n4\n7\n";

#[test]
fn scripted_game_pipes_through_interactive_stdin_and_the_self_play_ai_draws() {
    let app_name = "ml_tictactoe";
    let name = unique_name(&format!("ck-{app_name}"));
    let guard = Teardown::new(&name);
    let app = corpus_app(app_name);

    let stdout = run_ck_scripted(&name, &app, SCRIPT);

    // (1) The app announces it is learning by self-play (the Q-table training, not the
    // old supervised head).
    assert!(
        stdout.contains("learning tic-tac-toe by self-play"),
        "the app must train the self-play Q-table at startup; stdout was:\n{stdout}"
    );

    // (2) The 1-9 key legend is rendered once at start.
    assert!(
        stdout.contains(" 1 | 2 | 3 "),
        "the app must render the 1-9 key legend; stdout was:\n{stdout}"
    );

    // (3) The AI responded through the learned policy (piped stdin round-tripped to
    // the `read` leaf, so the human moves were consumed and the AI moved back).
    assert!(
        stdout.contains("AI (O) plays cell"),
        "the AI must announce its self-play-learned moves; stdout was:\n{stdout}"
    );

    // (4) The final board — the exact drawn grid the app rendered, block by block:
    // O and X interlock with no completed line for either side.
    let final_board = concat!(
        " O | X | O \n",
        "-----------\n",
        " X | X | O \n",
        "-----------\n",
        " X | O | X \n",
    );
    assert!(
        stdout.contains(final_board),
        "the final board must be the drawn grid; stdout was:\n{stdout}"
    );

    // (5) The game ends in a DRAW (a real terminal, NOT an EOF `Bye.`) — the perfect
    // AI blocked every threat, so the optimal human line only draws. It NEVER loses:
    // there is no `X (you) win!` in a game played against the converged agent.
    assert!(
        stdout.contains("Draw.") && !stdout.contains("X (you) win!"),
        "the game must end in the announced draw, never a human win; stdout was:\n{stdout}"
    );

    drop(guard);
}

// -- harness -----------------------------------------------------------------

/// `ckc --container <shared> --work <name> run <app> --stdlib <repo>/tests/corpus/stdlib
/// --interactive`, feeding `script` on stdin (piped, so no TTY) and returning the
/// captured stdout. The `--interactive` flag is what makes docker exec inherit this
/// piped stdin so the container app reads it.
fn run_ck_scripted(name: &str, app: &Path, script: &str) -> String {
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
        .arg("--interactive")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("spawn the `ckc` binary");
    child
        .stdin
        .take()
        .expect("child stdin is piped")
        .write_all(script.as_bytes())
        .expect("write the scripted game to the child's stdin");
    let out = child
        .wait_with_output()
        .expect("wait for the `ckc` run to finish");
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
