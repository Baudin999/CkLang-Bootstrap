//! The one way an integration test reaches the real `ckc` binary.
//!
//! Fourteen test targets drive `ckc` as a child process, and every one of them
//! carried its own byte-identical copy of this: thirteen were literally the same
//! function, and the fourteenth (`sizes_query`) had drifted into a weaker variant
//! that located the binary but never built it, so it depended on some *other*
//! test having run first. That is the shape of duplication that goes wrong
//! silently — a fix applied to one copy and not the other thirteen reads as
//! working code in review.
//!
//! This is a `tests/common/` module rather than a target: Cargo only promotes a
//! subdirectory to a test target when it holds a `main.rs`, so `mod.rs` is
//! compiled *into* each test binary that declares `mod common;`.
//!
//! # Why the nested `cargo build` is here and not in the caller
//!
//! `ckc` is a different package from `ck_driver`, so Cargo gives this test binary
//! no `CARGO_BIN_EXE_ckc` for it (that env var covers only the *same* package's
//! bins) and no ordering guarantee that `ckc` is built before a `ck_driver` test
//! runs. The nested `cargo build -p ckc` is what closes that gap. It is a
//! fingerprint check in the common case, and [`Once`] holds it to one call per
//! test binary.

use std::num::NonZero;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, Once};

/// Set by `scripts/test.sh` once it has built `ckc` itself, to skip the nested
/// `cargo build -p ckc` below.
///
/// The build is a no-op fingerprint check, but Cargo still has to start, read the
/// workspace, and take the target-dir lock — and it happens once per *test
/// binary*, so the suite pays it fourteen times over for a binary that a single
/// up-front build already produced. A bare `cargo test` (no harness, no env var)
/// keeps building it, so the default stays self-sufficient: this is an assertion
/// the caller earns, never an assumption the tests make.
const SKIP_BUILD: &str = "CK_TEST_CKC_PREBUILT";

/// Build (once per test binary) and locate the `ckc` binary.
///
/// # Panics
/// If `cargo build -p ckc` fails, or the binary is not next to the test
/// executable afterwards.
#[allow(
    dead_code,
    reason = "the module's inclusion model, as for `exit_code` below: since the \
              object-reading gates (`timer_table_size`, `raise_cell_size`) \
              joined this module for `symbol_size`, two of its members drive no \
              child process and never reach the binary. `expect` cannot stand \
              in — it would be unfulfilled in the other fourteen targets."
)]
pub fn ck_binary() -> PathBuf {
    static BUILD: Once = Once::new();
    BUILD.call_once(|| {
        if std::env::var_os(SKIP_BUILD).is_some() {
            return;
        }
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

/// How many items a [`sweep`] observes at once.
///
/// The SAME 12 as `.cargo/config.toml`'s `[build] jobs`, and for the same
/// reason: this machine has one interactive owner, sibling agents in other
/// worktrees, and a degraded core (`cpu_broken.md`). A gate that grabs every
/// core is indistinguishable from the synthetic load CLAUDE.md §5 forbids. One
/// number, one policy — raising either without the other makes the cap
/// a fiction.
pub const MAX_SWEEP_WORKERS: usize = 12;

/// Run `job` over every item across a bounded worker pool and return the `Some`
/// results **in item order**.
///
/// Two gates sweep a large, independent fixture set — `capability` (475 cells)
/// and `sizes_pin` (37 corpus directories, eight of which are five-second
/// drag-race benchmarks). Both were serial for the same non-reason: they were
/// written as `for` loops, not because any item needed the one before it. Each
/// materializes its own inputs, links its own binary into its own
/// `/work/<key>/` subdir, and reads back its own stream. On a 32-core machine
/// that meant one core doing all of it while the rest idled — the slowest
/// arrangement available, and per `cpu_broken.md` the one that concentrates
/// wear rather than spreading it.
///
/// **Order is part of the contract, not a nicety.** Both callers print a report
/// naming the exact text to write for each item they reject, and a report
/// shuffled by thread scheduling cannot be diffed between runs. Each worker
/// therefore records its item's INDEX with its result, and the results are
/// sorted back into serial order before anything is rendered — byte-identical
/// to what the `for` loop produced, which is how each conversion was verified.
///
/// `available_parallelism` honours the CPU affinity mask, so under a gate leg's
/// own `taskset` (`scripts/lib/rotate-cpus.sh`; the `test-rotate.sh` wrapper
/// that used to apply it is deleted) this already sees only the rotation's
/// cores; the `min` holds it at or below the cap on any machine.
#[allow(
    dead_code,
    reason = "the module's inclusion model, as for `ck_binary` above: \
              `tests/common/mod.rs` is compiled INTO each of the nineteen test \
              binaries that say `mod common;` (workspace `dead_code = \"deny\"` \
              therefore applies per binary), so a helper the two sweeping gates \
              call is genuinely dead in the other seventeen. `expect` cannot \
              stand in — it would be unfulfilled in those two."
)]
pub fn sweep<T, R, F>(items: &[T], job: F) -> Vec<R>
where
    T: Sync,
    R: Send,
    F: Fn(&T) -> Option<R> + Sync,
{
    let workers = std::thread::available_parallelism()
        .map_or(1, NonZero::get)
        .min(MAX_SWEEP_WORKERS)
        .min(items.len())
        .max(1);

    let next = AtomicUsize::new(0);
    let collected: Mutex<Vec<(usize, R)>> = Mutex::new(Vec::new());

    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(item) = items.get(index) else {
                        return;
                    };
                    if let Some(result) = job(item) {
                        collected
                            .lock()
                            .expect("the sweep results outlive every worker")
                            .push((index, result));
                    }
                }
            });
        }
    });

    let mut collected = collected
        .into_inner()
        .expect("the sweep results outlive every worker");
    collected.sort_by_key(|&(index, _)| index);
    collected.into_iter().map(|(_, result)| result).collect()
}

/// The exit code of a finished child — and a hard stop if it never exited.
///
/// On Unix [`ExitStatus::code`](std::process::ExitStatus::code) is `None` in
/// exactly one situation: the child was **killed by a signal**. A harness that
/// folds that to a sentinel (`unwrap_or(-1)`) turns "the compiler crashed" into
/// "the compiler returned a number", and the two harnesses that did so —
/// `sizes_pin` and `corpus_run` — both feed that number into a *committed
/// contract*. A `SIGSEGV` therefore surfaced as a pin drift telling the reader
/// "a number moved … re-pin with `CK_SIZES_PIN_BLESS=1`", and as a run-gate
/// mismatch telling the reader "to accept the new behavior, write `exit: -1` in
/// `<app>/run.md`". Following either instruction would have blessed a crash
/// into the baseline. (Observed 2026-08-13: a degraded CPU core signal-killed
/// `ckc` mid-gate and the drift report is what the agents saw.)
///
/// A signal death is never a measurement — nothing was observed — so it can
/// never be a value. It stops the gate, loudly, naming the signal.
///
/// # Panics
/// If the child was terminated by a signal rather than exiting.
#[allow(
    dead_code,
    reason = "`tests/common/mod.rs` is compiled INTO each test binary that says \
              `mod common;` (workspace `dead_code = \"deny\"` therefore applies \
              per binary), so a helper used by a subset of them is genuinely \
              dead in the rest — two of fourteen call this one. `expect` cannot \
              stand in: it would be *unfulfilled* in those two, trading one \
              error for another. The exemption is the module's inclusion model, \
              not this function."
)]
pub fn exit_code(status: std::process::ExitStatus, what: &str) -> i32 {
    status.code().unwrap_or_else(|| {
        panic!(
            "`{what}` was KILLED BY A SIGNAL ({status}) — it never exited, so \
             this run measured NOTHING.\n\
             This is not a drift and not a contract change: do not re-pin, do \
             not edit a `run.md`. A crashed toolchain is the defect.\n\
             Look at the crash before re-running: `coredumpctl list` and \
             `journalctl -k | grep -E 'segfault|trap invalid opcode'` (the \
             kernel line names the CPU the fault landed on)."
        )
    })
}

/// Search the test executable's ancestor directories for a sibling file `name`.
fn find_near_exe(name: &str) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.ancestors()
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}

// -- a minimal ELF64 symbol-table reader --------------------------------------
//
// Enough of the format to answer one question — "how big is this symbol?" —
// without taking an object-parsing dependency for a handful of assertions.
// Every offset below is the ELF64 spec's.
//
// It lives here rather than in one test file because two gates now ask that
// question of an emitted object — `timer_table_size` (the tick table) and
// `raise_cell_size` (the crash trail's cell) — and a second copy is the exact
// shape of duplication this module exists to retire.

/// `SHT_SYMTAB`.
const SHT_SYMTAB: u32 = 2;
/// Bytes per `Elf64_Shdr`.
const SHDR_BYTES: usize = 64;
/// Bytes per `Elf64_Sym`.
const SYM_BYTES: usize = 24;

/// The `st_size` of the symbol named `name` in an emitted object, or `None`
/// when the object declares no such symbol.
#[allow(
    dead_code,
    reason = "the module's inclusion model, as for `exit_code` above: \
              `tests/common/mod.rs` is compiled INTO every test binary that \
              says `mod common;`, and only the two object-reading gates call \
              this one."
)]
pub fn symbol_size(object: &[u8], name: &str) -> Option<u64> {
    let shoff = usize::try_from(u64_at(object, 0x28)?).ok()?;
    let shnum = usize::from(u16_at(object, 0x3c)?);
    for i in 0..shnum {
        let sh = shoff.checked_add(i.checked_mul(SHDR_BYTES)?)?;
        if u32_at(object, sh + 4)? != SHT_SYMTAB {
            continue;
        }
        let strtab = usize::try_from(u32_at(object, sh + 40)?).ok()?;
        let str_off = usize::try_from(u64_at(object, shoff + strtab * SHDR_BYTES + 24)?).ok()?;
        let off = usize::try_from(u64_at(object, sh + 24)?).ok()?;
        let size = usize::try_from(u64_at(object, sh + 32)?).ok()?;
        for s in (off..off.checked_add(size)?).step_by(SYM_BYTES) {
            let st_name = usize::try_from(u32_at(object, s)?).ok()?;
            if cstr_at(object, str_off.checked_add(st_name)?) == Some(name) {
                return u64_at(object, s + 16);
            }
        }
    }
    None
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn u64_at(bytes: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(bytes.get(at..at + 8)?.try_into().ok()?))
}

/// The NUL-terminated string starting at `at`.
fn cstr_at(bytes: &[u8], at: usize) -> Option<&str> {
    let rest = bytes.get(at..)?;
    let end = rest.iter().position(|&b| b == 0)?;
    std::str::from_utf8(&rest[..end]).ok()
}
