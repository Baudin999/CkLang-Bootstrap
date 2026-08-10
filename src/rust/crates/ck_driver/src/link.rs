//! The linker glue — "running belongs to running."
//!
//! The Cranelift backend ([`ck_codegen`]) hands the driver an object file's
//! bytes; this module writes them out and invokes the host system linker to
//! combine them with the freestanding crt (`ck_start.o`) into a runnable static
//! ELF, returning its path. Since FS8 this is the ONE link mode:
//! `-nostdlib -static -no-pie` — no libc, no Rust runtime, no `libck_rt.a`
//! (both died with the `ck_rt` crate). The split is the 2026-05-28 directive:
//! *lowering* emits the object, *running* links it.
//!
//! **Two spellings of the same link, `ld` preferred.** The `cc` driver adds
//! nothing this link needs — with `-nostdlib` it only re-spells the arguments
//! and execs `ld` — so the driver calls `ld` directly and keeps `cc` as the
//! portable fallback for a host where `ld` is absent or spells its flags
//! differently. The two are byte-for-byte interchangeable here: `ld -static
//! --no-pie --build-id` reproduces the GCC driver's output **exactly** (the
//! `--build-id` is the one thing the driver adds; without it the ELF is
//! identical minus the `.note.gnu.build-id` section), verified over the corpus.
//! Direct `ld` costs ~1.3 ms less per link than the `cc` round-trip.
//!
//! **Static linking.** The binary carries no dynamic-loader dependency: the
//! `ckc` container is **Alpine** (musl libc, no glibc loader), and a
//! `-nostdlib -static` ELF has nothing to resolve at load time — empty
//! `NEEDED`, `nm -u` empty (`docs/stdlib.md` §7). The same binary runs host-side,
//! so the host fixtures keep one code path. See
//! `docs/impl/runtime/02-container-orchestration.md`.

use std::path::{Path, PathBuf};
use std::process::Command;

/// Locate the freestanding crt object (`ck_start.o`) next to the running
/// executable — the hand-asm trampoline (`_start` + `ck_syscall`) the driver's
/// `build.rs` assembles into the profile target dir beside `ckc` (FS1,
/// `docs/stdlib.md` §6.1). Found by a search up the current exe's ancestor
/// directories (deployed: `~/.local/libexec` beside `ckc`). Returns `None` if
/// absent — the caller surfaces a "rebuild `ck_driver`" error.
#[must_use]
pub fn find_crt() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.ancestors()
        .map(|dir| dir.join("ck_start.o"))
        .find(|candidate| candidate.is_file())
}

/// A failure to link a compiled object into a runnable binary.
#[derive(Debug)]
pub enum LinkError {
    /// Writing the object / reading back a path on the temp filesystem failed.
    Io(std::io::Error),
    /// Neither linker spelling could be spawned (not installed / not on `PATH`);
    /// carries the `cc` fallback's spawn error, the portable one to report.
    LinkerNotFound(std::io::Error),
    /// The linker ran but exited non-zero; carries the `cc` fallback's captured
    /// stderr (the portable diagnostic), not `ld`'s.
    LinkFailed(String),
}

impl std::fmt::Display for LinkError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "link I/O error: {e}"),
            Self::LinkerNotFound(e) => write!(f, "could not run the system linker `cc`: {e}"),
            Self::LinkFailed(stderr) => write!(f, "`cc` failed to link:\n{stderr}"),
        }
    }
}

impl std::error::Error for LinkError {}

/// Link `object` (the emitted **`ck_entry`** program object) against the
/// freestanding crt at `crt` into `out_dir/name` — the one link mode
/// (`docs/stdlib.md` §8, FS8). Returns the binary's path. `out_dir` must already
/// exist; `ckc run` points it at the per-session bind-mount host directory so
/// the linked binary appears at `/work/<key>/<name>` inside the container with
/// no copy step (the mount is the only channel).
///
/// **No** libc, **no** `-lm`, **no** staticlib: `-nostdlib` drops the C
/// runtime and standard libraries; `-static` produces a loader-free binary
/// (so it runs in the musl Alpine container with no dynamic loader);
/// `-no-pie` fixes a non-PIE static ELF whose entry ABI matches the hand-asm
/// `_start` (a default-PIE static `-nostdlib` binary has a different entry
/// ABI and will not start). The result has an empty `NEEDED`, no undefined
/// symbols, and no libc/runtime symbols — the `docs/stdlib.md` §7 acceptance
/// properties, re-asserted by the freestanding gates. The crt supplies
/// `_start`, which calls the object's `ck_entry` then exits via
/// `ck_syscall(231, code)`.
///
/// # Errors
/// Returns [`LinkError`] if the object cannot be written, if neither linker
/// spelling can be spawned, or if the link fails (the `cc` fallback's captured
/// stderr rides along — see [`link_via_cc`]).
pub fn link_executable_freestanding_at(
    object: &[u8],
    crt: &Path,
    out_dir: &Path,
    name: &str,
) -> Result<PathBuf, LinkError> {
    let object_path = out_dir.join(format!("{name}.o"));
    let binary_path = out_dir.join(name);
    std::fs::write(&object_path, object).map_err(LinkError::Io)?;

    if link_via_ld(&object_path, crt, &binary_path) {
        return Ok(binary_path);
    }
    link_via_cc(&object_path, crt, &binary_path)?;
    Ok(binary_path)
}

/// Link with `ld` directly — the fast path. `true` when it produced the binary.
///
/// Any failure (no `ld` on `PATH`, an `ld` that rejects these flags, a genuine
/// link error) answers `false` so the caller re-links through [`link_via_cc`]:
/// a real error is then reported in the portable spelling, and a host without a
/// usable `ld` degrades silently rather than breaking. `ld`'s own stderr is
/// deliberately dropped — reporting two linkers' diagnostics for one failure is
/// noise, and `cc` is about to produce the authoritative one.
fn link_via_ld(object: &Path, crt: &Path, binary: &Path) -> bool {
    // `--build-id` is what the GCC driver adds on top of this argv; passing it
    // makes the output byte-identical to the `cc` spelling's.
    Command::new("ld")
        .arg("-static")
        .arg("--no-pie")
        .arg("--build-id")
        .arg(object)
        .arg(crt)
        .arg("-o")
        .arg(binary)
        .output()
        .is_ok_and(|out| out.status.success())
}

/// Link through the `cc` driver — the portable fallback, and the spelling whose
/// diagnostics the caller surfaces.
///
/// # Errors
/// [`LinkError::LinkerNotFound`] if `cc` cannot be spawned;
/// [`LinkError::LinkFailed`] if it exits non-zero.
fn link_via_cc(object: &Path, crt: &Path, binary: &Path) -> Result<(), LinkError> {
    let output = Command::new("cc")
        .arg("-nostdlib")
        .arg("-static")
        .arg("-no-pie")
        .arg(object)
        .arg(crt)
        .arg("-o")
        .arg(binary)
        .output()
        .map_err(LinkError::LinkerNotFound)?;

    if !output.status.success() {
        return Err(LinkError::LinkFailed(
            String::from_utf8_lossy(&output.stderr).into_owned(),
        ));
    }
    Ok(())
}
