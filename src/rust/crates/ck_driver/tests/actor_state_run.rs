//! The **MA3c-2a** gate (`plan.md` row 14c): an actor's `state { … }` block
//! is REAL persistent storage — one word per field at the base of the
//! actor's arena bump space (bytes 16, 24, …), reserved by the spawn-side
//! init (cursor → the post-state watermark), read by bare name, written by
//! `with mut` (the single mutation operator), and PERSISTENT across
//! dispatches through the `MA3c-1` two-word ABI's `state_region` word.
//!
//! Two runtime proofs over the `tests/corpus/actor_state` stone:
//!
//! - **the ordinary run path** (`compile_project_object` → container):
//!   `spawn` reads `seen`'s nonzero default (2), `with mut`-stores 7, and
//!   feeds the two-field re-read (3 + 7) into `verify`, which RAISES unless
//!   the sum is exactly 10 — crash-or-clean, so exit 0 IS the spawn-side
//!   exact-value proof (a stale read / lost write / offset swap / skipped
//!   default exits 101 with the report on stderr);
//! - **the probe** (`compile_state_probe`, the `MA3c-1` synthetic-driver
//!   precedent grown a REAL region): install → adopt → state init + spawn →
//!   dispatch the `receive<Int>` handler TWICE with the SAME region —
//!   d1 (m=4) reads `3 + 7 + 4 = 14` then `acc with mut acc + m` stores 7;
//!   d2 (m=14) reads `7 + 7 + 14 = 28` — the write PERSISTED. **Exit 42**
//!   exact-value: stale-read gives `14 + 24 = 38`, a lost default a
//!   different sum again, an offset swap yet another (the two fields carry
//!   distinct defaults).
//!
//! The compile-only companions pin the slice's honest scope-outs live on
//! the real run path: a wide (`String`) state field (`StateWidth` — MA4's
//! codec), a non-literal default (`StateDefault` — MA4), `with mut` on a
//! plain (non-`mut`) `let` local (the declared-mut rejection **E0746** — a
//! `with mut` target must be a `let mut` local or a `state` field), and bare
//! `=` staying EXACTLY today's parse error (the E0036 family — `with mut`
//! landing did not legalize `=`).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};

use ck_driver::compile::{compile_project_object, compile_state_probe};
use ck_driver::container;
use ck_driver::link::{find_crt, link_executable_freestanding_at};
use ck_driver::run::{work_dir_for, work_root};

/// d1: 3 + 7 + 4 = 14 (then `acc` ← 7); d2: 7 + 7 + 14 = 28. See the module
/// docs for why no broken state layout can reproduce the sum.
const EXPECTED_EXIT: i32 = 42;

/// The message words, in dispatch order (see [`EXPECTED_EXIT`]).
const MESSAGE_WORDS: &[i64] = &[4, 14];

/// The cross-dispatch proof: state written by one dispatch is read by the
/// next through the same region word — exact-value, freestanding, in the
/// container.
#[test]
fn state_persists_across_dispatches_through_the_region_word_freestanding() {
    build_toolchain();
    let name = unique_name("ck-actor-state");
    let guard = Teardown::new(&name);

    let probe = compile_state_probe(&corpus_app("actor_state"), &corpus_stdlib(), MESSAGE_WORDS)
        .expect("the actor_state stone compiles through the state probe");

    // The layout shape: two fields ⇒ words at 16 and 24, watermark 32 (the
    // cursor after init — the value MA3c-2b's per-dispatch reset rewinds to).
    assert_eq!(probe.field_count, 2, "the stone declares two state fields");
    assert_eq!(
        probe.watermark, 32,
        "two one-word fields after the two header words ⇒ the post-state watermark is byte 32"
    );

    let binary = link_probe(&name, &probe.object, "actor_state_probe");
    container::ensure(container::TEST_CONTAINER, &work_root()).expect("container up");
    let exit = container::exec(container::TEST_CONTAINER, &name, "actor_state_probe")
        .expect("docker exec the linked probe binary");
    assert_eq!(
        exit, EXPECTED_EXIT,
        "defaults + spawn-side write + cross-dispatch persistence must produce \
         14 + 28 (see the module docs' discriminators)"
    );

    assert_freestanding_elf(&binary, "actor_state probe");

    drop(guard);
}

/// The spawn-side proof through the ORDINARY actor path: `ckc run`'s exact
/// composition (`Supervisor::run` dispatches the state-init wrapper, which
/// reserves the block, stores the defaults, and calls the hoisted spawn
/// body) — crash-or-clean, so exit 0 is the exact-value observation.
#[test]
fn the_stone_runs_freestanding_through_the_ordinary_actor_path() {
    build_toolchain();
    let name = unique_name("ck-actor-state-run");
    let guard = Teardown::new(&name);

    let object = compile_project_object(
        &corpus_app("actor_state"),
        &corpus_stdlib(),
        ck_codegen::BackendOpt::default(),
    )
    .expect("the actor_state stone compiles on the `ckc run` path");
    let binary = link_probe(&name, &object, "actor_state");
    container::ensure(container::TEST_CONTAINER, &work_root()).expect("container up");
    let exit = container::exec(container::TEST_CONTAINER, &name, "actor_state")
        .expect("docker exec the linked stone binary");
    assert_eq!(
        exit, 0,
        "the spawn body's `verify(acc + seen)` raises (exit 101) unless the \
         defaults, the `with mut` store, and both reads hold exactly"
    );

    assert_freestanding_elf(&binary, "actor_state stone");

    drop(guard);
}

/// A `String` state field = the honest `LowerError::StateWidth`, naming
/// MA4's codec — live on the real run path.
#[test]
fn a_wide_state_field_reports_the_honest_width_error() {
    let err = compile_project_object(
        &fixture("wide_state"),
        &corpus_stdlib(),
        ck_codegen::BackendOpt::default(),
    )
    .expect_err("a String state field cannot ride one region word before MA4");
    let msg = err.to_string();
    assert!(
        msg.contains("does not ride one") && msg.contains("state region"),
        "the error states the one-word bootstrap; was:\n{msg}"
    );
    assert!(
        msg.contains("MA4"),
        "the error names MA4's codec as the closing slice; was:\n{msg}"
    );
}

/// A non-literal state default = the honest `LowerError::StateDefault`,
/// naming MA4's state codec — live on the run path.
#[test]
fn a_rich_state_default_reports_the_honest_default_error() {
    let err = compile_project_object(
        &fixture("rich_default"),
        &corpus_stdlib(),
        ck_codegen::BackendOpt::default(),
    )
    .expect_err("a computed state default cannot lower before MA4");
    let msg = err.to_string();
    assert!(
        msg.contains("state` field default") && msg.contains("does not lower"),
        "the error names the default scope-out; was:\n{msg}"
    );
    assert!(
        msg.contains("MA4"),
        "the error names MA4's state codec as the closing slice; was:\n{msg}"
    );
}

/// `with mut` on a plain (non-`mut`) `let` local = the declared-mut rejection
/// **E0746**, caught at the type stage: a `with mut` target must be a `let mut`
/// local or an actor `state` field. (Before the `let mut` slice this was the
/// later `LowerError::WithMutTarget`; the type stage now names it earlier and
/// more precisely.) A `let mut x` local rebind, by contrast, compiles and runs —
/// exercised by the `let_mut` corpus app.
#[test]
fn with_mut_on_a_plain_let_local_is_rejected() {
    let err = compile_project_object(
        &fixture("with_mut_local"),
        &corpus_stdlib(),
        ck_codegen::BackendOpt::default(),
    )
    .expect_err("`with mut` on a non-`mut` `let` local is E0746");
    let msg = err.to_string();
    assert!(
        msg.contains("E0746"),
        "the declared-mut rejection fires E0746; was:\n{msg}"
    );
    assert!(
        msg.contains("let mut") && msg.contains("mutable"),
        "the error points at the `let mut` fix; was:\n{msg}"
    );
}

/// Bare `=` stays EXACTLY today's error: a state-field assignment statement
/// still breaks the block parse (the E0036 family) — `with mut` landing did
/// not quietly legalize `=` (docs/actors.md · the carve-out: there is NO
/// bare-`=` reassignment).
#[test]
fn a_bare_assignment_stays_todays_parse_error() {
    let err = compile_project_object(
        &fixture("bare_assign"),
        &corpus_stdlib(),
        ck_codegen::BackendOpt::default(),
    )
    .expect_err("bare `=` must stay a parse error");
    let msg = err.to_string();
    assert!(
        msg.contains("E0036"),
        "the bare assignment fires the block-close parse error, unchanged; was:\n{msg}"
    );
}

// -- harness -----------------------------------------------------------------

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

/// The corpus app directory `<repo>/tests/corpus/<name>`.
fn corpus_app(name: &str) -> PathBuf {
    repo_root().join("tests").join("corpus").join(name)
}

/// The live freestanding stdlib every gate compiles against.
fn corpus_stdlib() -> PathBuf {
    corpus_app("stdlib")
}

/// A `tests/fixtures/state/<name>` error-fixture project.
fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("state")
        .join(name)
}

/// Write `object` into the per-run work dir and link it against the crt
/// into a freestanding binary named `bin` (the LC7 chain).
fn link_probe(name: &str, object: &[u8], bin: &str) -> PathBuf {
    let crt = find_crt().expect("ck_start.o next to the test executable (build ck_driver)");
    let out_dir = work_dir_for(name);
    std::fs::create_dir_all(&out_dir).expect("create the per-run work dir");
    link_executable_freestanding_at(object, &crt, &out_dir, bin).expect("freestanding link")
}

/// The freestanding acceptance properties (`docs/stdlib.md` §7): empty NEEDED,
/// no undefined symbols, no libc/`ck_rt` symbols, low KB. The measured size
/// is printed for the record.
fn assert_freestanding_elf(binary: &Path, label: &str) {
    let dynamic = readelf_d(binary);
    assert!(
        !dynamic.contains("NEEDED"),
        "a freestanding static ELF must have no `NEEDED` entries; `readelf -d` was:\n{dynamic}"
    );
    let undefined = nm_undefined(binary);
    assert!(
        undefined.trim().is_empty(),
        "a freestanding binary must have no undefined symbols; `nm -u` was:\n{undefined}"
    );
    let symbols = nm_all(binary);
    for forbidden in ["ck_rt", "printf", "malloc", "__libc"] {
        assert!(
            !symbols.contains(forbidden),
            "a freestanding binary must reference no `{forbidden}` symbol; `nm` contained it"
        );
    }
    let size = std::fs::metadata(binary).expect("binary metadata").len();
    println!("{label} binary: {size} bytes");
    assert!(
        size < 100 * 1024,
        "a freestanding state binary should be low KB, was {size} bytes"
    );
}

/// `readelf -d <binary>` output. Requires host binutils.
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

/// `nm <binary>` output (all symbols; scanned for forbidden names).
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
        let _ = std::fs::remove_dir_all(work_dir_for(&self.name));
    }
}

/// A process-unique work name so concurrent tests never contend.
fn unique_name(prefix: &str) -> String {
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}-{}-{seq}", std::process::id())
}

/// Build (once) the crt object the freestanding link needs.
fn build_toolchain() {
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
}
