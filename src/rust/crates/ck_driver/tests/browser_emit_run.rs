//! The **`browser_emit` exploration** gate: the browser seat's WIRE FORMAT
//! — the owner ruling of 2026-07-23 ("Test the HTML and the reactivity
//! through a browser… if we are reactive over http, we can be reactive over
//! Udp when native") made machine-checkable today, with zero actors, zero
//! networking, zero new floor surface. The stone builds the Counter
//! component's flat node table (the `plan_ui_html.md` §4 worked example),
//! runs the hand-desugared reactive tail (the `reactive_dirty` law) to fill
//! the bound-value slots, then EMITS the two payloads the `browser_counter`
//! gate will serve over the ratified `plan_actor_networking.md` wire, and
//! asserts both BYTE-FOR-BYTE:
//!
//! - the full PAGE, document order, open-element stack walk:
//!   `<div class="counter"><button><span id="ck-0-2">3</span> x 2 =
//!   <span id="ck-0-4">6</span></button></div>` (103 bytes, length pinned);
//! - the Inc handler's PATCH FRAGMENT response (the hx-swap-oob
//!   multi-fragment shape): `<span id="ck-0-2">3</span><span
//!   id="ck-0-4">6</span>` (52 bytes).
//!
//! A binding node serializes as `<span id="ck-<instance>-<node>">v</span>`
//! — the stable generated patch target of `plan_ui_reactivity.md` §5a. This
//! is the gate's serializer itself, not a mock: `browser_counter` reuses
//! these emitters behind the `serve_index_http`/`counter_http` machinery
//! once the actor slices land.
//!
//! - `browser_emit` → **exit 42**: page and fragment both matched
//!   byte-for-byte (10 = page mismatch, 11 = fragment mismatch).
//!
//! Freestanding "Done when" properties mirror `messaging_run.rs`: empty
//! NEEDED, empty `nm -u`, no libc/`ck_rt` symbols, low KB. Docker + host
//! binutils are hard requirements, so this is not `#[ignore]`d; a
//! process-unique work name plus a `Drop` guard keep it parallel-safe.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};

/// Both byte-for-byte assertions held: the emitted page (103 bytes) and the
/// emitted patch-fragment response (52 bytes).
const EXPECTED_EXIT: i32 = 42;

/// The browser seat's page + patch-fragment bytes emit correctly from the
/// node table + reactive slots, in pure CkLang — exit 42.
#[test]
fn fn_main_emits_the_browser_page_and_patch_fragment_byte_for_byte() {
    let app_name = "browser_emit";
    let name = unique_name(&format!("ck-{app_name}"));
    let guard = Teardown::new(&name);
    let app = corpus_app(app_name);

    let (exit, _stdout, stderr) = run_ck_capture(&name, &app);

    // (1) exit 42 — any wrong byte, length, id, or ordering in either
    // payload lands on 10 (page) or 11 (fragment).
    assert_eq!(
        exit, EXPECTED_EXIT,
        "the browser_emit `-> Int` main `{app_name}` should exit {EXPECTED_EXIT}; stderr was:\n{stderr}"
    );

    // The linked binary lands in the container bind-mount, named after the app dir.
    let binary = ck_driver::run::work_dir_for(&name).join(app_name);
    assert!(
        binary.is_file(),
        "the linked freestanding binary should exist at {}",
        binary.display()
    );

    // (2) empty NEEDED — no dynamic dependency.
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

    // (4) no libc / `ck_rt` symbols — no Rust runs in the binary; CkLang
    // serializes its own wire format.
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
        "a freestanding browser_emit binary should be low KB, was {size} bytes"
    );

    drop(guard);
}

// -- harness -----------------------------------------------------------------

/// `ckc --container <shared> --work <name> run <app> --stdlib <repo>/tests/corpus/stdlib`,
/// capturing both streams and returning `(exit_code, stdout_bytes, stderr)`.
fn run_ck_capture(name: &str, app: &Path) -> (i32, Vec<u8>, String) {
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
        output.stdout,
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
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

/// Build (once) and locate the `ckc` binary, returning the binary's path.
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
