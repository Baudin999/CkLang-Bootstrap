//! The **depth-first search** gate: the first ALGORITHM stone — the textbook
//! three-colour DFS (CLRS) over a 12-node directed graph, written as pure VALUE
//! code (`data Colour`, a `record Walk`, `fn rec<N>` recursion, node sets as
//! `Int`s) with no `Region`, no load, no store and no syscall anywhere in it —
//! compiles, links freestanding, and walks both components of its fixture graph
//! in exactly the right order.
//!
//! One fixture, exiting **42**:
//!
//! - `algorithms_DFS` — the graph is a total function (`neighbours(v)` is the
//!   SET of nodes `v` points at), two disjoint components: A, reachable from 0,
//!   carrying a back edge (8→0) and a diamond (3→6, 4→6), and B, the
//!   9→10→11→9 cycle A cannot reach. Each walk returns its whole state as a
//!   `Walk` — the discovered and finished sets, a base-16 DIGEST of the
//!   preorder (`order * 16 + v` per discovery), and the number of edges that
//!   found a GREY endpoint (a back edge — i.e. a cycle). Exit 42 pins eight
//!   properties (1..8 name the broken one): A's preorder is exactly
//!   `0 1 3 6 8 4 2 5 7` (0x13684257 = 325599831) over 9 nodes with
//!   `discovered == finished` (nothing stranded mid-walk), exactly ONE back
//!   edge, and no leak into B; B's preorder is `9 10 11` (0x9AB = 2475) with
//!   its own single back edge and no leak into A.
//!
//! Verified by mutation, not just by passing: exploring neighbours DESCENDING
//! instead of ascending keeps every count intact and breaks only the preorder
//! digest (exit 1), and collapsing GREY into BLACK — the one step that
//! distinguishes "on the current path" from "already finished" — loses the
//! cycle and breaks only the back-edge check (exit 4).
//!
//! The bounds are the walk's exact arithmetic: `rec<13>` because only a White
//! node recurses deeper, so a chain of frames is a chain of distinct nodes (≤12)
//! plus the terminal frame that finds a Grey or Black one, and `while<12>` for
//! the neighbour fold. The `while<12>` is policed for real (`while<N>` raises
//! `IterationBound::Exceeded`; `while_bound_exceeded` gates it); `rec<13>` only
//! SIZES the reservation today — recursion past a declared `rec<N>` is not
//! detected at runtime (verified: a `rec<3>` cycle recursing ten deep runs to
//! completion), so this gate's teeth against a descend-into-non-White
//! regression are the exit code, not the bound.
//!
//! Freestanding "Done when" properties mirror `let_mut_run.rs`: empty NEEDED,
//! empty `nm -u`, no libc/`ck_rt` symbols, low KB. Docker + host binutils
//! (`readelf`, `nm`) are hard requirements, so this is not `#[ignore]`d; a
//! process-unique work name plus a `Drop` guard keep it parallel-safe and
//! leak-free.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};

/// The proof chain's all-hold exit code (each broken property has its own
/// distinct code, 1..8).
const EXPECTED_EXIT: i32 = 42;

/// Both DFS walks colour exactly their own component, in exactly textbook
/// preorder, and each finds its component's cycle — freestanding.
#[test]
fn dfs_colours_both_components_in_preorder_and_finds_their_cycles_freestanding() {
    let app = "algorithms_DFS";
    let name = unique_name("ck-algorithms-dfs");
    let guard = Teardown::new(&name);
    let app_dir = corpus_app(app);

    let exit = run_ck(&name, &app_dir);

    // (1) exit code == the proof chain: both preorders, the component sizes,
    // finished == discovered, both back-edge counts, both no-leak checks.
    assert_eq!(
        exit, EXPECTED_EXIT,
        "`{app}`'s `-> Int` main should exit {EXPECTED_EXIT} (walk A preorder digest \
         325599831 over 9 nodes, all finished, one back edge; walk B digest 2475 \
         with its own back edge; neither leaking into the other component); a \
         non-42 code names the broken property (1..8)"
    );

    // The linked binary lands in the container bind-mount, named after the app dir.
    let binary = ck_driver::run::work_dir_for(&name).join(app);
    assert!(
        binary.is_file(),
        "the linked freestanding binary should exist at {}",
        binary.display()
    );

    // (2) empty NEEDED — no dynamic dependency (there is no memory in this app
    // at all: the graph is a function and the search state is a record).
    let dynamic = readelf_d(&binary);
    assert!(
        !dynamic.contains("NEEDED"),
        "a freestanding static ELF must have no `NEEDED` entries; `readelf -d` was:\n{dynamic}"
    );

    // (3) no undefined symbols.
    let undefined = nm_undefined(&binary);
    assert!(
        undefined.trim().is_empty(),
        "a freestanding binary must have no undefined symbols; `nm -u` was:\n{undefined}"
    );

    // (4) no libc / `ck_rt` symbols.
    let symbols = nm_all(&binary);
    for forbidden in ["ck_rt", "printf", "malloc", "__libc"] {
        assert!(
            !symbols.contains(forbidden),
            "a freestanding binary must reference no `{forbidden}` symbol; `nm` contained it"
        );
    }

    // (5) low KB.
    let size = std::fs::metadata(&binary).expect("binary metadata").len();
    assert!(
        size < 100 * 1024,
        "a freestanding DFS binary should be low KB, was {size} bytes"
    );

    drop(guard);
}

// -- harness -----------------------------------------------------------------

/// `ckc --container <shared> --work <name> run <app> --stdlib <repo>/tests/corpus/stdlib`,
/// returning the process exit code.
fn run_ck(name: &str, app: &Path) -> i32 {
    let stdlib = repo_root().join("tests").join("corpus").join("stdlib");
    let status = Command::new(ck_binary())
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
        .status()
        .expect("spawn the `ckc` binary");
    status.code().expect("`ck` exited with a status code")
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
