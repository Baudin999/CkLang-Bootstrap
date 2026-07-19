//! The **§1b postfix-coercion** gate (`plan_values_02.md` §1b): the letter-led
//! `<value>::Type` coercion surface folded onto a GENERAL postfix receiver —
//! not just a bare local (`x::T`, the path surface) or a literal (`8::T`), but
//! any completed postfix expression. The parser's postfix `::` arm wraps the
//! receiver in a `CoercionExpr`; the checker types the node at the target
//! (§1.4); and the Floor pass rides the SAME one `coerce` entry every other
//! surface uses — a scalar narrow is a single `ireduce`, an `Int -> usize`
//! identity retype a zero-instruction no-op. No new floor leaf, no per-receiver
//! codegen arm.
//!
//! One fixture, exiting **42**:
//!
//! - `coerce_postfix` — a gate that cannot pass trivially. `(300 + 211)::u8`
//!   coerces a **parenthesized arithmetic** value and narrows it to the byte
//!   `255` (`ireduce`; an identity fold would keep `511`, so `nback == 255` is
//!   the load-bearing proof the conversion runs). `take((300 + 211)::usize)`
//!   feeds the coercion into a **strict `usize` parameter** at the call site
//!   (§1a strict-in) and round-trips to `511`. `src()::u8` coerces a **call
//!   result** and narrows it to `255`. All three checks complete the exit-42
//!   chain; a wrong direction or a dropped conversion breaks a distinct check.
//!
//! Freestanding "Done when" properties mirror `int_convert_run.rs`: empty
//! NEEDED, empty `nm -u`, no libc/`ck_rt` symbols (integer widen/narrow is
//! native x86 — `movzx`/`mov` — with no Cranelift libcall), low KB. Docker +
//! host binutils (`readelf`, `nm`) are hard requirements, so this is not
//! `#[ignore]`d; a process-unique work name plus a `Drop` guard keep it
//! parallel-safe.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};

/// Exit 42 after a proven postfix-coercion chain — a parenthesized-arithmetic
/// narrow, a strict-`usize` call-site feed, and a call-result narrow.
const EXPECTED_EXIT: i32 = 42;

/// Coerce postfix receivers to pinned values and prove the conversions are
/// GENUINE — `(300 + 211)::u8` truncates to `255`, `(300 + 211)::usize` feeds a
/// strict `usize` parameter and round-trips to `511`, and `src()::u8` narrows a
/// call result to `255` — freestanding, exit 42.
#[test]
fn fn_main_coerces_postfix_receivers_to_pinned_values() {
    let app_name = "coerce_postfix";
    let name = unique_name(&format!("ck-{app_name}"));
    let guard = Teardown::new(&name);
    let app = corpus_app(app_name);

    let exit = run_ck(&name, &app);

    // (1) exit code == the value the proven coercion proof-chain reaches.
    assert_eq!(
        exit, EXPECTED_EXIT,
        "the postfix-coercion `-> Int` main `{app_name}` should exit {EXPECTED_EXIT}"
    );

    // The linked binary lands in the container bind-mount, named after the app dir.
    let binary = ck_driver::run::work_dir_for(&name).join(app_name);
    assert!(
        binary.is_file(),
        "the linked freestanding binary should exist at {}",
        binary.display()
    );

    // (2) empty NEEDED — no dynamic dependency (widen/narrow is native x86).
    let dynamic = readelf_d(&binary);
    assert!(
        !dynamic.contains("NEEDED"),
        "a freestanding static ELF must have no `NEEDED` entries; `readelf -d` was:\n{dynamic}"
    );

    // (3) no undefined symbols (a libcall would leave one).
    let undefined = nm_undefined(&binary);
    assert!(
        undefined.trim().is_empty(),
        "a freestanding binary must have no undefined symbols; `nm -u` was:\n{undefined}"
    );

    // (4) no libc / `ck_rt` symbols (integer widen/narrow is a native
    // `movzx`/`mov`, so no Cranelift libcall either).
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
        "a freestanding postfix-coercion binary should be low KB, was {size} bytes"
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
