//! The **B5 bit-scalar** gate (`plan_values.md` §2/§10 Phase B): `bit` is a
//! first-class scalar VALUE TYPE — a value ∈ {0, 1}, a DISTINCT primitive that
//! shares `Bool`'s one-word `I8` repr but is a different type, distinguished
//! statically. A `bit` literal lowers via BOTH surfaces (the annotated
//! definition `let i: bit = 1` and the value turbofish `1::<bit>`), and a `bit`
//! crosses a `fn` boundary byte-exact, riding the ONE generic scalar tier (a new
//! `bit` leaf's size-1 repr over the 1-byte `I8` word, no per-type arm, no new floor
//! leaf; the ISA row-set stays 23). `bit` offers `==`/`!=` (an unsigned `icmp`
//! over the word) and NO arithmetic; bitwise `& | ^ ~ << >>` are the bitwise
//! slice's (B6) concern.
//!
//! One fixture, exiting **42**:
//!
//! - `bit_scalar` — constructs `bit` values by annotation (`let one: bit = 1`)
//!   AND by turbofish (`let one2 = 1::<bit>`); proves `==` (an annotated `1` vs a
//!   turbofish `1`, an annotated `0` vs a turbofish `0`) and `!=` (`1 != 0`) over
//!   the word; and crosses a `fn` boundary both ways — `id(b: bit) -> bit`
//!   (param + return) and `hi()`/`lo() -> bit` (a fn returning a bit literal).
//!   Each result proven against an independently-sourced value by a full-width
//!   `==` in a `match` (exit codes truncate to 8 bits), all six true completing
//!   the exit-42 chain; mutating one bit operand flips a distinct non-42 exit.
//!
//! Freestanding "Done when" properties mirror `bool_scalar_run.rs`: empty NEEDED,
//! empty `nm -u`, no libc/`ck_rt` symbols (the bit ops are pure native Cranelift
//! `iconst`/`icmp` — no libcall), low KB. Docker + host binutils (`readelf`,
//! `nm`) are hard requirements, so this is not `#[ignore]`d; a process-unique
//! work name plus a `Drop` guard keep it parallel-safe and leak-free.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};

/// Exit 42 after six proven bit properties (two `==`, one `!=`, a bit crossing a
/// fn as param+return, and two fns returning a bit literal).
const EXPECTED_EXIT: i32 = 42;

/// Exercise `bit` as a real scalar value type — `let i: bit = 1` (annotation) and
/// `1::<bit>` (turbofish) literals, `==`/`!=`, and a `fn`-boundary crossing —
/// proven freestanding, exit 42.
#[test]
fn fn_main_runs_bit_as_a_real_scalar_end_to_end() {
    let app_name = "bit_scalar";
    let name = unique_name(&format!("ck-{app_name}"));
    let guard = Teardown::new(&name);
    let app = corpus_app(app_name);

    let exit = run_ck(&name, &app);

    // (1) exit code == the value the proven bit proof-chain sums to.
    assert_eq!(
        exit, EXPECTED_EXIT,
        "the bit-scalar `-> Int` main `{app_name}` should exit {EXPECTED_EXIT}"
    );

    // The linked binary lands in the container bind-mount, named after the app dir.
    let binary = ck_driver::run::work_dir_for(&name).join(app_name);
    assert!(
        binary.is_file(),
        "the linked freestanding binary should exist at {}",
        binary.display()
    );

    // (2) empty NEEDED — no dynamic dependency (bit ops are native Cranelift, no
    // allocator, no floor leaf).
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

    // (4) no libc / `ck_rt` symbols (and no Cranelift libcall).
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
        "a freestanding bit-scalar binary should be low KB, was {size} bytes"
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
