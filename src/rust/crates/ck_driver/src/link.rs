//! The linker glue — "running belongs to running."
//!
//! The Cranelift backend ([`ck_lower::codegen`]) hands the driver an object
//! file's bytes; this module writes them out and invokes the host system linker
//! (`cc`) to combine them with the `ck_rt` floor static library into a runnable
//! native binary, returning its path. F3 takes that binary and runs it in the
//! `ck` container; F2 runs it host-side only (the gating fixtures). The split is
//! the 2026-05-28 directive: *lowering* emits the object, *running* links it.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

/// A failure to link a compiled object into a runnable binary.
#[derive(Debug)]
pub enum LinkError {
    /// Writing the object / reading back a path on the temp filesystem failed.
    Io(std::io::Error),
    /// `cc` could not be spawned (not installed / not on `PATH`).
    LinkerNotFound(std::io::Error),
    /// `cc` ran but exited non-zero; carries its captured stderr.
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

/// A monotonic suffix so concurrently-running fixtures never collide on a temp
/// path within one process.
static SEQ: AtomicU64 = AtomicU64::new(0);

/// Link `object` (Cranelift's emitted object bytes) against the `ck_rt` floor
/// static library at `floor_lib`, producing a runnable host binary in a fresh
/// temp directory. Returns the binary's path.
///
/// # Errors
/// Returns [`LinkError`] if the temp files cannot be written, if `cc` cannot be
/// spawned, or if `cc` exits non-zero (the captured stderr rides along).
pub fn link_executable(object: &[u8], floor_lib: &Path) -> Result<PathBuf, LinkError> {
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("ck-f2-{}-{seq}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(LinkError::Io)?;

    let object_path = dir.join("program.o");
    let binary_path = dir.join("program");
    std::fs::write(&object_path, object).map_err(LinkError::Io)?;

    // `cc` drives the platform's startfiles + system linker: it provides `crt0`
    // (which calls our emitted `main`) and resolves the floor's `ck_rt_exit_code`
    // out of the static archive. Rust's staticlib bundles the std symbols `main`
    // pulls in. `-lm` covers the floor's libm references on glibc.
    let output = Command::new("cc")
        .arg(&object_path)
        .arg(floor_lib)
        .arg("-o")
        .arg(&binary_path)
        .arg("-lm")
        .output()
        .map_err(LinkError::LinkerNotFound)?;

    if !output.status.success() {
        return Err(LinkError::LinkFailed(
            String::from_utf8_lossy(&output.stderr).into_owned(),
        ));
    }
    Ok(binary_path)
}
