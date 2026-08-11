//! The client half: connect, send one request, read one response, close.
//!
//! Deliberately dumb, and deliberately without a fallback. A `--serve` client
//! that quietly compiled locally when it could not reach a server would hide the
//! two failures worth knowing about — no server running, and a server running the
//! wrong compiler — behind a number that is merely slower than expected. So a
//! connect failure is an error that names the socket.

use std::path::{Path, PathBuf};

use super::identity::BuildIdentity;
use super::wire::{self, Kind, Request};

/// What a served transaction answered: the two streams verbatim, the exit code
/// to adopt, and the artifact when the transaction produced one.
///
/// The public shape of a transaction's result — it is what
/// `tests/serve_equivalence.rs` compares against a fresh process's bytes.
#[derive(Debug, Clone)]
pub struct Answer {
    /// The exit status the caller should adopt.
    pub code: i32,
    /// Bytes for the caller's stdout.
    pub stdout: String,
    /// Bytes for the caller's stderr.
    pub stderr: String,
    /// The emitted object, for a successful `object` transaction; empty otherwise.
    pub artifact: Vec<u8>,
}

/// Ask a resident compiler at `socket` to **check** the project at `app` against
/// `stdlib`, exactly as `ckc check <app> --stdlib <stdlib>` would.
///
/// `bold` is the **caller's** stderr style, passed in rather than sampled here,
/// for the same reason [`crate::check::project_text`] takes it: it is a property
/// of the process the answer is destined for. Sampling it inside this function
/// also made it unpinnable from a test — `serve_equivalence` compares a served
/// answer against one rendered at a style it chooses, and a client that read the
/// *test harness's* terminal instead disagreed with that baseline whenever the
/// suite ran on a tty. The CLI edge (`crate::served_check`) supplies its own.
///
/// # Errors
/// A message naming the socket and what went wrong: no server, a foreign or
/// truncated response, or an identity this process could not read.
pub fn request_check(
    socket: &Path,
    app: &Path,
    stdlib: &Path,
    traps: bool,
    bold: bool,
) -> Result<Answer, String> {
    send(socket, app, stdlib, Kind::Check, traps, "speed", bold)
}

/// Ask a resident compiler at `socket` for the **object bytes** of the project at
/// `app` against `stdlib`, compiled at `opt`.
///
/// # Errors
/// As [`request_check`]. A *compile* failure is not an error here — it arrives as
/// an [`Answer`] with a non-zero code and the rendered diagnostics on `stderr`,
/// which is what the local path does with it too.
pub fn request_object(
    socket: &Path,
    app: &Path,
    stdlib: &Path,
    opt: ck_codegen::BackendOpt,
) -> Result<Answer, String> {
    // The `--opt` flag word, which is what the wire carries and what the server
    // parses back with `BackendOpt::from_flag`. Spelled here rather than asked of
    // `ck_codegen` because the backend's own flag-word accessor is private; the
    // round-trip through `from_flag` is what keeps the two spellings honest, and
    // `serve_equivalence` compiles at both levels, so a drift is a red gate.
    let word = match opt {
        ck_codegen::BackendOpt::None => "none",
        ck_codegen::BackendOpt::Speed => "speed",
    };
    // `bold` is dead weight on this kind: the server's `object` transaction
    // answers with raw bytes, or with a `RunError::Compile` rendered by its own
    // `Display`, which has no style to pick. Sent as `false` rather than as this
    // process's ambient style so the request is a function of its arguments.
    send(socket, app, stdlib, Kind::Object, false, word, false)
}

/// Canonicalize the two roots, connect, round-trip one transaction.
///
/// The paths are resolved **here**, on the caller's side, for the same reason
/// `check_cmd` and `run_project` resolve them locally: the loader attributes
/// app-owned files by `starts_with(app_root)`, and a relative spelling normalizes
/// differently than the loader's own lexical normalization. Sending a relative
/// path would also make the answer depend on the *server's* cwd, which is
/// nobody's idea of where the app is.
fn send(
    socket: &Path,
    app: &Path,
    stdlib: &Path,
    kind: Kind,
    traps: bool,
    opt: &str,
    bold: bool,
) -> Result<Answer, String> {
    let identity = BuildIdentity::current()?;
    let request = Request {
        identity: identity.hash,
        kind,
        app: resolve(app)?,
        stdlib: resolve(stdlib)?,
        traps,
        opt: opt.to_owned(),
        bold,
        cwd: std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/")),
    };
    let mut stream = std::os::unix::net::UnixStream::connect(socket).map_err(|e| {
        format!(
            "could not reach a resident compiler at `{}`: {e} — start one with `ckc serve`",
            socket.display()
        )
    })?;
    wire::write_request(&mut stream, &request)
        .map_err(|e| format!("could not send a request to `{}`: {e}", socket.display()))?;
    let response = wire::read_response(&mut stream)
        .map_err(|e| format!("`{}` answered badly: {e}", socket.display()))?;
    Ok(Answer {
        code: response.code,
        stdout: response.stdout,
        stderr: response.stderr,
        artifact: response.artifact,
    })
}

/// Resolve a path argument to its canonical, absolute form.
fn resolve(path: &Path) -> Result<PathBuf, String> {
    std::fs::canonicalize(path)
        .map_err(|e| format!("ckc: could not resolve `{}`: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With nothing listening, the client says so and names the socket — it does
    /// not silently fall back to compiling locally, which would turn "your server
    /// is not running" into "the compiler got slower".
    #[test]
    fn an_absent_server_is_a_named_error() {
        let socket = std::env::temp_dir().join(format!("ck-absent-{}.sock", std::process::id()));
        drop(std::fs::remove_file(&socket));
        let err = request_check(&socket, Path::new("."), Path::new("."), false, false)
            .expect_err("no server is listening");
        assert!(
            err.contains(&socket.display().to_string()),
            "the error names the socket it tried: {err}"
        );
        assert!(
            err.contains("ckc serve"),
            "…and says how to start one: {err}"
        );
    }
}
