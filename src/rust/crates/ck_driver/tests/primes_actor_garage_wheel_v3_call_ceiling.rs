//! Gate 1 — the **deterministic call-count ceiling** for the wheel-30030
//! drag-race stone (`tests/corpus/primes_actor_garage_wheel_v3`), the
//! machine-independent sibling of `primes_actor_garage_wheel_v3_run`'s ≥5 s
//! floor (Gate 2, in that file). Where the run gate measures *passes/5s* —
//! real but host-load-sensitive — this gate counts `call` instructions in the
//! emitted freestanding binary: a fixed, deterministic property of the
//! compile that a regression class like operators-B2 (every glyph operator
//! compiling to a real `Call` onto a one-instruction Prelude impl fn) moves
//! by a large, discrete step, with zero variance from host load, thermal
//! throttling, or scheduler noise.
//!
//! Background (owner mandate, 2026-07-19): operators-B2 landed the dispatch
//! half of the trait-method law but not its emission half, silently costing
//! `wheel_v3` 5.4× (55k → 10.2k passes/5s; binary call count 262). The
//! direct-to-instruction inline law (commit 02eaf8e,
//! `ck_lower/tests/lowering_inline_leaf.rs`) repaired it: call count 262 →
//! 135, passes back to ~55k. This gate pins the repaired shape so that class
//! of regression fails the build instead of quietly landing.
//!
//! **RATCHET** (`CLAUDE.md` operating rule 3 / `plan_execution.md` §4): 135
//! is the measured post-repair call count, not a round number. When a future
//! change legitimately lowers it (a leaner Floor IR shape, an additional
//! inline law), lower [`CALL_COUNT_CEILING`] to the new measured value in the
//! SAME commit. Raising it back up is not a ratchet tightening — it needs an
//! owner-visible justification (a comment here citing the design reason, not
//! just the new number) because it is spending back the operators-B2 repair.
//!
//! No Docker required: this gate compiles + links the app in-process through
//! the driver's own `compile`/`link` modules (the same stages
//! [`ck_driver::run::run_project`] drives, minus the container `exec`), so it
//! is fast and belongs in the default suite — unlike the ~5 s garage-tier
//! race in `primes_actor_garage_wheel_v3_run.rs`. Host binutils (`objdump`)
//! is a hard requirement, matching the freestanding sibling gates
//! (`freestanding_actor_run.rs` et al.), none of which are `#[ignore]`d
//! either.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

use ck_codegen::BackendOpt;

/// The ratcheting call-count ceiling — see the module doc's **RATCHET** note.
/// 132 is the cranelift-0.133.1 measurement (262 → 135 at 02eaf8e → 132 at the
/// bump — better emission, ratcheted per operating rule 3); a
/// local build on a different `cc`/binutils toolchain measured 132, still
/// comfortably inside the ceiling — a few `call`s of toolchain slack is
/// expected and tolerated, a return to the 262-call pre-repair shape is not.
const CALL_COUNT_CEILING: usize = 132;

/// The wheel-30030 drag-race stone's binary must never regress past its
/// post-repair call count: compile + link the app freestanding (no
/// execution, no Docker), disassemble with `objdump -d`, and count `call`
/// instructions by an exact mnemonic match (so `syscall` — a different
/// mnemonic entirely — never counts, and no substring match can drag in an
/// unrelated opcode).
#[test]
fn wheel_v3_binary_call_count_stays_at_or_below_the_post_repair_ceiling() {
    let app_name = "primes_actor_garage_wheel_v3";
    let app_root = corpus_app(app_name);
    let stdlib_root = repo_root().join("tests").join("corpus").join("stdlib");

    let object =
        ck_driver::compile::compile_project_object(&app_root, &stdlib_root, BackendOpt::Speed)
            .unwrap_or_else(|e| panic!("compiling `{app_name}` to an object failed: {e}"));

    let crt = ck_driver::link::find_crt()
        .expect("the freestanding crt (`ck_start.o`) should sit beside the test executable");

    let work_dir = unique_scratch_dir(app_name);
    std::fs::create_dir_all(&work_dir).expect("create the scratch link dir");
    let guard = Teardown::new(work_dir.clone());

    let binary =
        ck_driver::link::link_executable_freestanding_at(&object, &crt, &work_dir, app_name)
            .unwrap_or_else(|e| panic!("linking `{app_name}` freestanding failed: {e}"));
    assert!(
        binary.is_file(),
        "the linked freestanding binary should exist at {}",
        binary.display()
    );

    let count = count_call_instructions(&binary);
    println!("wheel_v3 binary call count: {count}");
    assert!(
        count <= CALL_COUNT_CEILING,
        "wheel_v3's binary call count regressed: {count} calls, ceiling is \
         {CALL_COUNT_CEILING} (the post-operators-B2-repair measurement, commit \
         02eaf8e). Every glyph operator compiling to a real `Call` instead of \
         inlining its one-leaf impl body is exactly the 5.4x regression class \
         this gate exists to catch — see the module doc before raising the \
         ceiling."
    );

    drop(guard);
}

// -- disassembly -------------------------------------------------------------

/// Count `call`/`callq` instructions in `binary`'s disassembly via
/// `objdump -d`, matching the **mnemonic column exactly** — never a substring
/// match — so `syscall`, `callq`-as-a-symbol-name, or any other token
/// containing "call" can never inflate the count.
///
/// `objdump -d` emits one instruction per line as
/// `  <addr>:\t<hex bytes>\t<mnemonic>  <operands>`; the mnemonic is the
/// first whitespace-separated token of the field after the last tab.
fn count_call_instructions(binary: &Path) -> usize {
    let out = Command::new("objdump")
        .arg("-d")
        .arg(binary)
        .output()
        .expect("spawn `objdump` (host binutils is a sanctioned dev dependency)");
    assert!(
        out.status.success(),
        "`objdump -d {}` failed:\n{}",
        binary.display(),
        String::from_utf8_lossy(&out.stderr)
    );
    let disasm = String::from_utf8_lossy(&out.stdout);
    disasm
        .lines()
        .filter(|line| {
            let Some(after_bytes) = line.rsplit_once('\t') else {
                return false;
            };
            let mnemonic = after_bytes.1.split_whitespace().next().unwrap_or("");
            mnemonic == "call" || mnemonic == "callq"
        })
        .count()
}

// -- harness -----------------------------------------------------------------

/// Removes this test's scratch link dir on drop.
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

/// A process-unique scratch directory under the host temp root — this gate
/// never touches the shared `ck-work` bind-mount root (it never runs a
/// container), so it gets its own namespace instead.
fn unique_scratch_dir(prefix: &str) -> PathBuf {
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "ck-call-ceiling-{prefix}-{}-{seq}",
        std::process::id()
    ))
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
