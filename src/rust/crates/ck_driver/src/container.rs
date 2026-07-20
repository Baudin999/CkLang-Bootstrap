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
use std::time::{Duration, Instant};

/// The pinned base image. Alpine is the locked F3 image (musl libc); the binary
/// is statically linked so it runs here despite the missing glibc loader (see
/// [`crate::link`]). Pinned to a concrete tag for reproducibility; a digest pin
/// is a follow-up nice-to-have.
pub const ALPINE_IMAGE: &str = "alpine:3.21";

/// The one long-lived container the whole test suite shares. The container gates
/// (`tests/*_run.rs`) and the corpus harness all `--work <unique>` into this
/// single container instead of each booting its own Alpine, so `cargo test`
/// pays the ~one container start once rather than ~once per gate. Each gate still
/// links its own binary into its own `/work/<unique>/` subdir and reads back its
/// own `meta.stream` there, so isolation is preserved (distinct binaries,
/// distinct streams; parallel `docker exec` into one container is safe). Kept
/// separate from the CLI default (`ckc`) so a developer's `ckc run` and the test
/// suite never contend on one container. Cleaned by `scripts/clean.sh`.
pub const TEST_CONTAINER: &str = "ck-test";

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
/// When a fixed `name` is shared across processes (the [`TEST_CONTAINER`] the
/// gates all reuse), `cargo test`'s multi-threaded run makes several processes
/// call `ensure` at once: they all see "not running" and all try `docker run
/// --name <name>`. One wins; the rest get docker's `name … is already in use`.
/// That is not a real failure — the container the loser wanted now exists — so
/// this keys off that specific error and RE-CHECKS `is_running`, returning
/// [`Attach::Reused`] once the winner's container is up (a short bounded poll
/// covers the tiny created→running window). Any other `docker run` failure is
/// propagated unchanged.
///
/// # Errors
/// [`ContainerError`] if `docker` cannot be spawned or a subcommand fails.
pub fn ensure(name: &str, work: &Path) -> Result<Attach, ContainerError> {
    if is_running(name)? {
        return Ok(Attach::Reused);
    }
    let mount = format!("{}:/work", work.display());
    match capture(&[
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
    ]) {
        Ok(_) => Ok(Attach::Started),
        // A concurrent `ensure(<same name>)` won the create race. The container
        // exists now; wait for the winner's `docker run -d` to reach running and
        // report `Reused`. If it never comes up, the name-clash was with some
        // other (unexpected) container — surface the original error honestly.
        Err(ContainerError::Docker(stderr)) if is_name_in_use(&stderr) => {
            for _ in 0..50 {
                if is_running(name)? {
                    return Ok(Attach::Reused);
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            Err(ContainerError::Docker(stderr))
        }
        Err(other) => Err(other),
    }
}

/// Whether a `docker run` stderr is the "the container name is already in use"
/// clash — the benign signal that a concurrent [`ensure`] won the create race
/// for a shared container name (not a genuine orchestration failure).
fn is_name_in_use(stderr: &str) -> bool {
    stderr.contains("is already in use")
}

/// `docker exec` the binary at `/work/<work_subdir>/<bin>` inside container
/// `name`, streaming its stdout/stderr to the host terminal, and return its exit
/// code (128 if it was killed by a signal and reports no code).
///
/// The `work_subdir` is the per-run subdirectory of the bind-mount root: the
/// container mounts the whole `<work root>` at `/work`, so each run lives in its
/// own `/work/<work_subdir>/`. That is what lets many runs share ONE container
/// without stepping on each other — distinct binaries, distinct meta streams.
///
/// The exec sets the working directory to `/work/<work_subdir>` (`-w`): a
/// **freestanding** binary (FS6/FS8 — every binary now) has no libc `getenv`,
/// so there is no env-var channel; its CkLang `Meta.ck` `openat`s the
/// *relative* path `meta.stream`, which resolves against this CWD to the same
/// per-run file the host reads back ([`crate::meta`]). (The pre-FS8 libc floor
/// read a `CK_META_STREAM` env var instead; that channel died with `ck_rt`.)
///
/// # Errors
/// [`ContainerError`] if `docker` cannot be spawned. A non-zero *program* exit
/// is **not** an error — it is the returned code (the program's value).
pub fn exec(name: &str, work_subdir: &str, bin: &str) -> Result<i32, ContainerError> {
    exec_inner(name, work_subdir, bin, false)
}

/// The **interactive** variant of [`exec`]: the docker exec is given `-i` and the
/// child **inherits** the driver's stdin, so a container app can read the terminal
/// (fd 0) — a piped or TTY stdin reaches the CkLang `read` leaf inside the
/// container. Everything else is identical to [`exec`]; the non-interactive path is
/// untouched (stdin stays [`Stdio::null`], no `-i`). Gated behind `ckc run
/// --interactive` (owner decision 2026-07-20: attach stdin in the driver, behind an
/// explicit interactive flag). This is a DRIVER change; the compiled binary and the
/// floor are unaffected.
///
/// # Errors
/// [`ContainerError`] if `docker` cannot be spawned. A non-zero *program* exit
/// is **not** an error — it is the returned code (the program's value).
pub fn exec_interactive(name: &str, work_subdir: &str, bin: &str) -> Result<i32, ContainerError> {
    exec_inner(name, work_subdir, bin, true)
}

/// The shared body of [`exec`] / [`exec_interactive`]. When `interactive` is false
/// (every existing caller) the exec is byte-for-byte the historical one: no `-i`,
/// `stdin` = [`Stdio::null`]. When true, `-i` is appended and the child inherits
/// the driver's stdin.
fn exec_inner(
    name: &str,
    work_subdir: &str,
    bin: &str,
    interactive: bool,
) -> Result<i32, ContainerError> {
    let workdir = format!("/work/{work_subdir}");
    let program = format!("/work/{work_subdir}/{bin}");
    let mut command = Command::new("docker");
    command.arg("exec").arg("-w").arg(&workdir);
    if interactive {
        // `-i` keeps docker exec's stdin open and forwarded to the container
        // process; the child inherits the driver's own stdin (a pipe or TTY).
        command.arg("-i");
    }
    command.arg(name).arg(&program);
    command.stdin(if interactive {
        Stdio::inherit()
    } else {
        Stdio::null()
    });
    let status = command.status().map_err(ContainerError::DockerNotFound)?;
    Ok(status.code().unwrap_or(128))
}

/// Time a no-op `docker exec <name> /bin/true` — the host-side cost of the exec
/// plumbing alone (docker-CLI spawn, client→daemon round-trip, container
/// attach), with zero program work inside (`/bin/true` is busybox in the stock
/// Alpine image). This is the **baseline** the run reporter subtracts from an
/// app exec's wall-clock to *estimate* the program's own runtime when the
/// binary emitted no meta stream to observe — a bare `fn main` boots no actor,
/// so nothing stamps the meta timestamps, and in-container sub-10ms timing is
/// not available (busybox `date` is seconds-only, `/proc/uptime` centisecond;
/// verified 2026-07-05). Host-side exec-minus-baseline is the honest substitute,
/// and it is always *reported as an estimate*, never as the observed span.
///
/// # Errors
/// [`ContainerError`] if `docker` cannot be spawned or the exec fails.
pub fn exec_baseline(name: &str) -> Result<Duration, ContainerError> {
    let start = Instant::now();
    capture(&["exec", name, "/bin/true"])?;
    Ok(start.elapsed())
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
