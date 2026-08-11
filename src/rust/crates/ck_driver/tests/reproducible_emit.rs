//! The **reproducible-build gate** (owner mandate, 2026-08-10: "the binaries
//! need to be byte comparable. It's really important").
//!
//! The same `ckc` on the same input must emit the **same bytes** — every time,
//! in every process. Before this gate the compiler failed that outright: 45 of
//! the 108 compiling corpus entries emitted a different (semantically equal)
//! binary on each run, because the FS3 cross-module lowering fixpoint swept its
//! targets out of a `std::collections::HashSet`. `RandomState` seeds itself
//! **per process**, so the emission order of `ck_user_fn_<id>` shifted between
//! runs, and with it every function address, every `.Ldata` rodata index and
//! the tail alignment pad. See `compile/cross_module.rs` (R-det).
//!
//! **Why two child processes and not one in-process double compile.** A double
//! compile inside this test would share ONE `RandomState` seed, so a hash-order
//! leak would reproduce identically both times and the gate would pass while
//! the compiler stayed irreproducible — a fake gate. The only honest witness is
//! two separate processes, so the test re-execs its own binary (`--exact`, with
//! [`CHILD_APP`] set) once per emission and diffs the artifacts on disk.
//!
//! Each child emits BOTH halves of the chain so a regression says which half
//! moved: the **object** (pure compiler output — Cranelift's bytes) and the
//! **linked freestanding ELF** (what the owner actually ships).
//!
//! All three entries are drawn from the 45 that were nondeterministic, so this
//! gate would have caught the defect: `counter` (actors + compile-time
//! dispatch), `records_04` (a whole record crossing the actor boundary both
//! ways) and `tensor_backprop` (a large multi-module tensor closure). Together
//! they cost ~1.3 s of the suite — six child compiles, no container.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

/// Corpus entries compiled twice. Every one was in the nondeterministic 45.
const ENTRIES: &[&str] = &["counter", "records_04", "tensor_backprop"];

/// Set on the re-exec'd child: the corpus app directory it must emit.
const CHILD_APP: &str = "CK_REPRO_CHILD_APP";

/// Set on the re-exec'd child: the `<prefix>` it writes `<prefix>.o` and
/// `<prefix>.elf` to.
const CHILD_OUT: &str = "CK_REPRO_CHILD_OUT";

/// This test's own name, for the child's `--exact` filter.
const TEST_NAME: &str = "the_same_compiler_on_the_same_input_emits_byte_identical_artifacts";

/// Two independent processes compiling the same corpus entry must produce a
/// byte-identical object AND a byte-identical linked ELF.
#[test]
fn the_same_compiler_on_the_same_input_emits_byte_identical_artifacts() {
    // Child mode: emit one artifact pair and return. Must stay first — the
    // parent half below would otherwise re-exec forever.
    if let Ok(app) = std::env::var(CHILD_APP) {
        emit_once(Path::new(&app));
        return;
    }

    let scratch = unique_scratch_dir();
    std::fs::create_dir_all(&scratch).expect("create the gate's scratch dir");
    let guard = Teardown::new(scratch.clone());

    for entry in ENTRIES {
        let app = corpus_app(entry);
        let a = spawn_emit(&app, &scratch.join(format!("{entry}_a")));
        let b = spawn_emit(&app, &scratch.join(format!("{entry}_b")));

        for artifact in ["o", "elf"] {
            let left = read(&suffixed(&a, artifact));
            let right = read(&suffixed(&b, artifact));
            assert_eq!(
                left.len(),
                right.len(),
                "`{entry}`: two runs of the same compiler emitted {artifact} artifacts of \
                 different length ({} vs {}) — emission is not reproducible; the usual cause \
                 is a `HashMap`/`HashSet` whose iteration order reaches codegen (see \
                 `compile/cross_module.rs`, R-det)",
                left.len(),
                right.len()
            );
            assert!(
                left == right,
                "`{entry}`: two runs of the same compiler emitted DIFFERENT {artifact} bytes \
                 (first difference at offset {}) — emission is not reproducible; the usual \
                 cause is a `HashMap`/`HashSet` whose iteration order reaches codegen (see \
                 `compile/cross_module.rs`, R-det)",
                first_difference(&left, &right)
            );
        }
    }

    drop(guard);
}

/// Compile + link `app` in THIS process, writing `<out>.o` (the object codegen
/// produced) and `<out>.elf` (the linked freestanding binary). The child half.
fn emit_once(app: &Path) {
    let out = PathBuf::from(std::env::var(CHILD_OUT).expect("the child's output prefix"));
    let app = app.canonicalize().expect("canonicalize the corpus app");
    let stdlib = repo_root()
        .join("tests")
        .join("corpus")
        .join("stdlib")
        .canonicalize()
        .expect("canonicalize the corpus stdlib");

    // `BackendOpt::default()` is `Speed`, the validated level the `run` /
    // `disassemble` paths compile at — so this gate covers the emission the
    // owner actually ships.
    let opt = ck_driver::compile::BackendOpt::default();
    let object = ck_driver::compile::compile_project_object(&app, &stdlib, opt)
        .unwrap_or_else(|e| panic!("compile {}: {e:?}", app.display()));
    std::fs::write(suffixed(&out, "o"), &object).expect("write the object");

    let crt = ck_driver::link::find_crt().expect("the `ck_start.o` crt beside the test binary");
    let link_dir = suffixed(&out, "link");
    std::fs::create_dir_all(&link_dir).expect("create the child's link dir");
    let binary = ck_driver::link::link_executable_freestanding_at(&object, &crt, &link_dir, "p")
        .expect("link the freestanding binary");
    std::fs::copy(&binary, suffixed(&out, "elf")).expect("keep the linked ELF");
    let _ = std::fs::remove_dir_all(&link_dir);
}

/// `<prefix>.<ext>` — an APPEND, deliberately not `Path::with_extension`, which
/// would *replace* a prefix's trailing `.a` / `.b` run marker and silently point
/// both runs of an entry at ONE path (a gate that compares a file to itself and
/// always passes). Learned the hard way while building this gate.
fn suffixed(prefix: &Path, ext: &str) -> PathBuf {
    let mut name = prefix.file_name().expect("an artifact prefix").to_owned();
    name.push(".");
    name.push(ext);
    prefix.with_file_name(name)
}

/// Re-exec this test binary in child mode for `app`, writing to `out`, and
/// return `out`. A fresh process is the whole point: it reseeds `RandomState`.
fn spawn_emit(app: &Path, out: &Path) -> PathBuf {
    let exe = std::env::current_exe().expect("this test binary's own path");
    // Captured, not inherited: the child is a libtest binary of its own and its
    // summary would otherwise interleave into this run's output. Surfaced only
    // when the child fails, where it is the whole diagnostic.
    let done = Command::new(exe)
        .args(["--exact", TEST_NAME, "--test-threads", "1"])
        .env(CHILD_APP, app)
        .env(CHILD_OUT, out)
        .output()
        .expect("re-exec this test binary in child mode");
    assert!(
        done.status.success(),
        "the child emit of {} failed ({}); its output was:\n{}{}",
        app.display(),
        done.status,
        String::from_utf8_lossy(&done.stdout),
        String::from_utf8_lossy(&done.stderr)
    );
    out.to_path_buf()
}

/// Read one emitted artifact, failing with the path when it is missing.
fn read(path: &Path) -> Vec<u8> {
    std::fs::read(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

/// The first offset at which two artifacts disagree — the assertion message's
/// pointer at where emission diverged.
fn first_difference(left: &[u8], right: &[u8]) -> usize {
    left.iter()
        .zip(right)
        .position(|(a, b)| a != b)
        .unwrap_or_else(|| left.len().min(right.len()))
}

/// Removes this run's scratch dir on drop (objects, ELFs, link dirs).
struct Teardown {
    dir: PathBuf,
}

impl Teardown {
    fn new(dir: PathBuf) -> Self {
        Self { dir }
    }
}

impl Drop for Teardown {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// A process-unique scratch dir so concurrent gates never contend.
fn unique_scratch_dir() -> PathBuf {
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("ck-repro-{}-{seq}", std::process::id()))
}

/// The corpus app directory `<repo>/tests/corpus/<name>`.
/// Resolve the app by NAME across both corpus roots (`ck_cktest::corpus_app_dir`),
/// so moving an app between `tests/corpus/` and `tests/corpus_test_run/` does not
/// break this gate.
fn corpus_app(name: &str) -> PathBuf {
    ck_cktest::corpus_app_dir(&repo_root(), name)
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
