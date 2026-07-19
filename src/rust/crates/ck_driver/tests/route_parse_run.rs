//! The **route-parser** stone: the pure-CkLang span-based route matcher
//! (`tests/corpus/stdlib/RouteParser.ck`) proven end to end. A `-> Int` `fn main`
//! matches five request paths against typed route patterns — an exact literal
//! match, a literal mismatch, an extra-segment mismatch, a one-`{id: Int}`
//! placeholder route (capturing + `parse_int`), a two-placeholder route
//! (`{id: Int}` + `{slug}`, both spans captured), and a too-few-segments
//! mismatch — and exits `42` iff EVERY case holds (distinct non-42 codes name the
//! failing case; see the app header). Patterns/paths enter as `String`s carved
//! into `Region`s by the live `Bytes::of_str`/`str_len` selectors; captured spans
//! are `Region`s (2 words — debt #50); the `Int` conversion is digit-accumulate
//! (no `/`/`%` — debt #51).
//!
//! The matcher is 100% CkLang over the registered floor ISA (`Floor::load::<u8>`,
//! `while<N>` loops, a fixed per-call scratch frame) — NO production Rust, NO new
//! intrinsic, NO floor change. The remaining assertions are the "Done when"
//! no-libc freestanding properties (empty `NEEDED`, empty `nm -u`, no
//! libc/`ck_rt` symbols, low KB). Resolves against the **live** freestanding
//! stdlib (`tests/corpus/stdlib`, including `RouteParser.ck`).
//!
//! Docker + host binutils (`readelf`, `nm`) are hard requirements, so this is not
//! `#[ignore]`d; a process-unique work name plus a `Drop` guard keep it
//! parallel-safe and leak-free.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};

/// Exit 42 iff all five route-matching cases hold.
const EXPECTED_EXIT: i32 = 42;

/// A `-> Int` `fn main` matches five request paths against typed route patterns
/// through the pure-CkLang `RouteParser` (literal match/mismatch, one- and
/// two-placeholder capture + `parse_int`, too-few-segments) and exits with 42 iff
/// every case holds; the linked binary is freestanding (empty NEEDED, no
/// undefined symbols, no libc/`ck_rt` symbols, low KB).
#[test]
fn fn_main_matches_typed_routes_through_the_cklang_route_parser_freestanding() {
    let app_name = "route_parse";
    let name = unique_name(&format!("ck-{app_name}"));
    let guard = Teardown::new(&name);
    let app = corpus_app(app_name);

    let exit = run_ck(&name, &app);

    // (1) exit code == 42 — every route-matching case held: exact literal match
    // (0 captures), literal mismatch (-1), extra-segment mismatch (-1), one
    // `{id: Int}` placeholder (1 capture, id == 42), two placeholders
    // (`{id: Int}` + `{slug}`: id == 7, slug == "ck"), and too-few segments (-1).
    // A distinct non-42 code names the failing case (see the app header).
    assert_eq!(
        exit, EXPECTED_EXIT,
        "the route-parser stone `{app_name}` should exit {EXPECTED_EXIT} \
         (1=exact-match, 2=literal-mismatch, 3=extra-segment, 4/5=one-placeholder \
         count/parse, 6/7/8/9=two-placeholder count/id/slug-len/slug-bytes, \
         10=too-few-segments)"
    );

    // The linked binary lands in the container bind-mount, named after the app dir.
    let binary = ck_driver::run::work_dir_for(&name).join(app_name);
    assert!(
        binary.is_file(),
        "the linked freestanding binary should exist at {}",
        binary.display()
    );

    // (2) empty NEEDED — no dynamic dependency (the matcher is raw syscalls + math).
    let dynamic = readelf_d(&binary);
    assert!(
        !dynamic.contains("NEEDED"),
        "a freestanding static ELF must have no `NEEDED` entries; `readelf -d` was:\n{dynamic}"
    );

    // (3) no undefined symbols — every reference (incl. `ck_syscall`) is resolved.
    let undefined = nm_undefined(&binary);
    assert!(
        undefined.trim().is_empty(),
        "a freestanding binary must have no undefined symbols; `nm -u` was:\n{undefined}"
    );

    // (4) no libc / `ck_rt` symbols — the matcher is native CkLang over the floor.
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
        "a freestanding route-parser binary should be low KB, was {size} bytes"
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
