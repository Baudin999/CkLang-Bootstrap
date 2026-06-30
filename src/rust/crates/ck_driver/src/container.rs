//! The `ckc` container scaffold (slice F3) — "running belongs to running."
//!
//! A CkLang program is a real native binary; the engine that hosts it is a
//! long-lived **Alpine** container the `ckc` driver orchestrates over the `docker`
//! CLI. This module owns that lifecycle: detect-or-start the named container,
//! `docker exec` a binary that the compiler dropped into the bind-mount, stream
//! its output, and propagate its exit code. It owns the *mount and execution*
//! only — the meta-stream file that will live in the same mount is F4's job
//! (`docs/impl/runtime/02-container-orchestration.md`).
//!
//! Everything crosses through one bind-mount (`<host work dir> → /work`): the
//! binary in, the meta stream out. No `docker cp`, no volumes, no stdin piping —
//! the mount is the channel (2026-05-28 lock). The container is *dumb*: stock
//! Alpine, no CkLang tooling inside; all interpretation is host-side.

use std::path::Path;
use std::process::{Command, Output, Stdio};

/// The pinned base image. Alpine is the locked F3 image (musl libc); the binary
/// is statically linked so it runs here despite the missing glibc loader (see
/// [`crate::link`]). Pinned to a concrete tag for reproducibility; a digest pin
/// is a follow-up nice-to-have.
pub const ALPINE_IMAGE: &str = "alpine:3.21";

/// A failure to orchestrate the container over the `docker` CLI.
#[derive(Debug)]
pub enum ContainerError {
    /// `docker` could not be spawned (not installed / not on `PATH`). Docker is
    /// a hard F3 requirement, so this is fatal, not a fallback trigger.
    DockerNotFound(std::io::Error),
    /// A `docker` subcommand ran but exited non-zero; carries its stderr.
    Docker(String),
}

impl std::fmt::Display for ContainerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::DockerNotFound(e) => {
                write!(f, "could not run `docker` (F3 requires it on PATH): {e}")
            }
            Self::Docker(stderr) => write!(f, "docker failed:\n{stderr}"),
        }
    }
}

impl std::error::Error for ContainerError {}

/// Whether [`ensure`] started a fresh container or attached to a running one.
/// `ckc run` reports it; the gating fixtures assert the second `run` is `Reused`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Attach {
    /// No container by this name was running, so one was started.
    Started,
    /// A container by this name was already running and was reused.
    Reused,
}

/// Is a container named exactly `name` currently running?
///
/// # Errors
/// [`ContainerError`] if `docker` cannot be spawned or `docker ps` fails.
pub fn is_running(name: &str) -> Result<bool, ContainerError> {
    // `^name$` anchors the otherwise-substring name filter to an exact match.
    let out = capture(&[
        "ps",
        "--filter",
        &format!("name=^{name}$"),
        "--format",
        "{{.Names}}",
    ])?;
    let listed = String::from_utf8_lossy(&out.stdout);
    Ok(listed.lines().any(|line| line.trim() == name))
}

/// Detect-or-start the container `name` with `work` bind-mounted at `/work`.
/// A running container is reused; otherwise one is started detached, `--rm`
/// (it vanishes when stopped), running `sleep infinity` so it stays alive
/// across many `docker exec`s within the session.
///
/// # Errors
/// [`ContainerError`] if `docker` cannot be spawned or a subcommand fails.
pub fn ensure(name: &str, work: &Path) -> Result<Attach, ContainerError> {
    if is_running(name)? {
        return Ok(Attach::Reused);
    }
    let mount = format!("{}:/work", work.display());
    capture(&[
        "run",
        "-d",
        "--name",
        name,
        "--rm",
        "-v",
        &mount,
        ALPINE_IMAGE,
        "sleep",
        "infinity",
    ])?;
    Ok(Attach::Started)
}

/// `docker exec` the binary at `/work/bin` inside container `name`, streaming
/// its stdout/stderr to the host terminal, and return its exit code (128 if it
/// was killed by a signal and reports no code).
///
/// The exec sets `CK_META_STREAM=/work/meta.stream` (slice F4): the floor linked
/// into the binary appends its meta events to that file, which the host reads
/// back through the same bind-mount ([`crate::meta`]).
///
/// # Errors
/// [`ContainerError`] if `docker` cannot be spawned. A non-zero *program* exit
/// is **not** an error — it is the returned code (the program's value).
pub fn exec(name: &str, bin: &str) -> Result<i32, ContainerError> {
    let meta_env = format!(
        "{}=/work/{}",
        ck_rt::META_STREAM_ENV,
        crate::meta::META_STREAM_FILE
    );
    let status = Command::new("docker")
        .args(["exec", "-e", &meta_env, name, &format!("/work/{bin}")])
        .stdin(Stdio::null())
        .status()
        .map_err(ContainerError::DockerNotFound)?;
    Ok(status.code().unwrap_or(128))
}

/// Tear the container down (`docker rm -f`). Idempotent: removing an
/// already-gone container is reported by docker on stderr, which the caller may
/// ignore for best-effort teardown.
///
/// # Errors
/// [`ContainerError`] if `docker` cannot be spawned or `docker rm` fails (e.g.
/// no such container).
pub fn stop(name: &str) -> Result<(), ContainerError> {
    capture(&["rm", "-f", name])?;
    Ok(())
}

/// Run `docker <args>` capturing stdout/stderr, mapping a spawn failure to
/// [`ContainerError::DockerNotFound`] and a non-zero exit to
/// [`ContainerError::Docker`].
fn capture(args: &[&str]) -> Result<Output, ContainerError> {
    let out = Command::new("docker")
        .args(args)
        .output()
        .map_err(ContainerError::DockerNotFound)?;
    if out.status.success() {
        Ok(out)
    } else {
        Err(ContainerError::Docker(
            String::from_utf8_lossy(&out.stderr).into_owned(),
        ))
    }
}
