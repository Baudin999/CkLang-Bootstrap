//! `ck run <file>.ck` — the end-to-end execution orchestration (slice F3).
//!
//! Ties the three responsibilities together without owning any of them: compile
//! the file's `main` to object bytes ([`crate::compile`]), link it into the
//! session bind-mount ([`crate::link`]), and run it in the named container
//! ([`crate::container`]), propagating the exit code. The bind-mount host
//! directory is keyed by container name — `docker` fixes a container's mounts at
//! creation, so every `ck run` against the same container must reuse the same
//! host directory, or a second run's freshly-linked binary would not be visible
//! inside the already-running container.

use std::path::{Path, PathBuf};

use crate::{compile, container, link};

/// What one `ck run` did: the program's exit code, whether the container was
/// freshly started or reused, and where the binary was dropped. The gating
/// fixtures read `attach` (reuse) and `work_dir` (binary-in-`/work`).
#[derive(Debug)]
pub struct RunOutcome {
    /// The program's process exit code, propagated from inside the container.
    pub exit_code: i32,
    /// Whether this run started the container or attached to a running one.
    pub attach: container::Attach,
    /// The host directory bind-mounted at `/work`; the linked binary lives here.
    pub work_dir: PathBuf,
    /// The binary's file name (`/work/<binary_name>` inside the container).
    pub binary_name: String,
}

/// A failure somewhere along the compile → link → run chain.
#[derive(Debug)]
pub enum RunError {
    /// The file failed to compile (front-end / type-check / codegen).
    Compile(compile::CompileError),
    /// Linking the object into a runnable binary failed.
    Link(link::LinkError),
    /// A `docker` orchestration step failed.
    Container(container::ContainerError),
    /// The session work directory could not be created.
    Io(std::io::Error),
    /// `libck_rt.a` was not found next to the `ck` executable.
    NoFloorLib,
}

impl std::fmt::Display for RunError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Compile(e) => write!(f, "{e}"),
            Self::Link(e) => write!(f, "ck: {e}"),
            Self::Container(e) => write!(f, "ck: {e}"),
            Self::Io(e) => write!(f, "ck: could not create the work directory: {e}"),
            Self::NoFloorLib => write!(
                f,
                "ck: the floor library `libck_rt.a` was not found next to `ck` — build `ck_rt` first"
            ),
        }
    }
}

impl std::error::Error for RunError {}

/// Compile, link, and run `path`'s `main` inside the container `container_name`,
/// starting that container if it is not already up.
///
/// # Errors
/// [`RunError`] if any stage fails. A non-zero *program* exit is reported in
/// [`RunOutcome::exit_code`], not as an error.
pub fn run_file(path: &Path, container_name: &str) -> Result<RunOutcome, RunError> {
    let object = compile::compile_main_object(path).map_err(RunError::Compile)?;
    let work_dir = work_dir_for(container_name);
    std::fs::create_dir_all(&work_dir).map_err(RunError::Io)?;
    let binary_name = binary_name_for(path);
    let floor = link::find_floor_lib().ok_or(RunError::NoFloorLib)?;
    link::link_executable_at(&object, &floor, &work_dir, &binary_name).map_err(RunError::Link)?;

    let attach = container::ensure(container_name, &work_dir).map_err(RunError::Container)?;
    let exit_code = container::exec(container_name, &binary_name).map_err(RunError::Container)?;
    Ok(RunOutcome {
        exit_code,
        attach,
        work_dir,
        binary_name,
    })
}

/// The per-container bind-mount host directory: `<temp>/ck-work/<container>`.
/// Stable across runs against the same container so its fixed `/work` mount
/// keeps pointing at the directory the compiler drops binaries into.
#[must_use]
pub fn work_dir_for(container_name: &str) -> PathBuf {
    std::env::temp_dir().join("ck-work").join(container_name)
}

/// The binary name for a source path: its file stem (`main.ck` → `main`),
/// falling back to `program` for a pathological stem.
fn binary_name_for(path: &Path) -> String {
    path.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("program")
        .to_owned()
}
