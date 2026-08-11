//! The **exotic-literal FOLD** gate (`plan_literals` §5, slice 8d-i·b): a
//! `newtype`'s claimed literal const-folds to an immediate at compile time.
//!
//! `fn main() -> Int { let d: Date = 2026-07-20; d.value }` — the `2026-07-20`
//! date literal is claimed by the stdlib's `impl Literal<Date>`. The CkLang
//! matcher (run at compile time by the bounded evaluator) lexes it to ONE
//! `TypedLit` token, and the SAME claim's `from_literal`
//! (`Date(days_from_civil(y, mo, d))`) is const-folded over the segmented
//! captures — `days_from_civil(2026, 7, 20) = 20654` days since 1970-01-01. The
//! fold lowers to a SINGLE `iconst 20654` (`0x50ae`) by the generic value-type
//! law: NO runtime call to `days_from_civil`, NO parser, NO per-literal codegen
//! arm — the same fold a `Char` const rides. `.value` reads the scalar-rep
//! newtype's underlying word, so `main` returns `20654`; the process exit code is
//! its low byte, `20654 & 0xFF = 174`.
//!
//! The gate proves three things: (1) the program RUNS and exits 174 — so the
//! literal lexed, folded, and lowered; (2) the entry carries the folded word as
//! an IMMEDIATE (`0x50ae` in the disassembly) — the fold is a fold; (3) no
//! `days_from_civil` symbol survives — nothing was deferred to runtime. Plus the
//! freestanding properties (empty NEEDED, no undefined / libc / `ck_rt` symbols,
//! low KB), matching `let_int_run.rs`.
//!
//! Docker + host binutils (`readelf`, `nm`, `objdump`) are hard requirements, so
//! this is not `#[ignore]`d; a process-unique container name plus a `Drop` guard
//! keep it parallel-safe and leak-free.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};

/// `days_from_civil(2026, 7, 20)` = 20654 days since 1970-01-01 — the value the
/// `Date` literal folds to; `0x50ae` as the entry's immediate.
const FOLDED_DAYS: i64 = 20654;

/// The observed exit code: the low byte of the folded epoch-day count.
const EXPECTED_EXIT: i32 = (FOLDED_DAYS & 0xFF) as i32; // 20654 & 0xFF = 174

/// A `-> Int` `fn main` folds a `2026-07-20` date literal to the immediate
/// `20654`, reads it via `.value`, and exits with its low byte (174); the linked
/// binary is freestanding, carries the folded immediate, and calls no fold fn.
#[test]
fn fn_main_folds_a_date_literal_to_an_immediate_freestanding() {
    let name = unique_name("ck-date-literal");
    let guard = Teardown::new(&name);
    let app = corpus_app("date_literal");

    let exit = run_ck(&name, &app);

    // (1) exit code == the folded epoch-day count's low byte — proof the literal
    // lexed, const-folded at compile time, and lowered to a value.
    assert_eq!(
        exit, EXPECTED_EXIT,
        "the folded date literal ({FOLDED_DAYS}) should exit with its low byte ({EXPECTED_EXIT})"
    );

    let binary = ck_driver::run::work_dir_for(&name).join("date_literal");
    assert!(
        binary.is_file(),
        "the linked freestanding binary should exist at {}",
        binary.display()
    );

    // (2) the fold is a FOLD: the entry carries the folded word as an immediate
    // (`0x50ae` = 20654), never a call to the fold fn.
    let disasm = objdump_d(&binary);
    assert!(
        disasm.contains("0x50ae"),
        "the folded date value 20654 (0x50ae) must appear as an immediate in the entry; \
         `objdump -d` was:\n{disasm}"
    );

    // (3) no runtime fold: `days_from_civil` (the `from_literal` helper) was run at
    // COMPILE time — no symbol for it survives into the binary.
    let symbols = nm_all(&binary);
    assert!(
        !symbols.contains("days_from_civil"),
        "the fold ran at compile time; no `days_from_civil` symbol should survive; `nm` had it"
    );

    // Freestanding properties (matching `let_int_run.rs`).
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
    for forbidden in ["ck_rt", "printf", "malloc", "__libc"] {
        assert!(
            !symbols.contains(forbidden),
            "a freestanding binary must reference no `{forbidden}` symbol; `nm` contained it"
        );
    }
    let size = std::fs::metadata(&binary).expect("binary metadata").len();
    assert!(
        size < 100 * 1024,
        "a freestanding date-literal binary should be low KB, was {size} bytes"
    );

    drop(guard);
}

// -- harness -----------------------------------------------------------------

/// `ckc --container <name> run <app> --stdlib <repo>/tests/corpus/stdlib`,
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

/// `objdump -d <binary>` output (disassembly; the folded immediate is scanned
/// for). Requires host binutils.
fn objdump_d(binary: &Path) -> String {
    let out = Command::new("objdump")
        .arg("-d")
        .arg(binary)
        .output()
        .expect("spawn `objdump -d`");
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

/// `nm <binary>` output (all symbols; scanned for the fold fn + forbidden names).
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

/// A process-unique container name so concurrent tests never contend.
fn unique_name(prefix: &str) -> String {
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}-{}-{seq}", std::process::id())
}

/// The corpus app directory `<repo>/tests/corpus/<name>`.
fn corpus_app(name: &str) -> PathBuf {
    repo_root().join("tests").join("corpus_test_run").join(name)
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
