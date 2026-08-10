//! The listener and the transaction — the server half of `ckc serve`.
//!
//! One connection, one request, one response, one close. Not because a
//! multiplexed protocol would be hard, but because a compilation transaction is
//! the unit of work here and a connection that carries exactly one of them has
//! no state of its own to get wrong.
//!
//! Single-threaded by deliberate choice this slice: correctness of ONE
//! transaction at a time first, measured, gated. See the note on
//! [`accept_loop`] for what concurrency would and would not buy, and what has to
//! be true before it is taken.

use std::io::Write;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use super::identity::BuildIdentity;
use super::wire::{self, Kind, Request, Response};

/// Run the resident compiler until this `ckc` binary is rebuilt.
///
/// Binds `socket` (or this build's derived path), pre-warms the stdlib artifact
/// against `stdlib` when one is resolvable, and then answers transactions until
/// [`BuildIdentity::rebuilt`] says the compiler underneath it has been replaced.
///
/// # Errors
/// Reported to stderr and surfaced as a failing [`ExitCode`]: a socket that could
/// not be bound (including "another server is already live here"), or an identity
/// that could not be read.
#[must_use]
pub fn serve(socket: Option<PathBuf>, stdlib: Option<PathBuf>) -> ExitCode {
    let identity = match BuildIdentity::current() {
        Ok(identity) => identity,
        Err(message) => {
            eprintln!("ckc: {message}");
            return ExitCode::FAILURE;
        }
    };
    let path = socket.unwrap_or_else(|| identity.default_socket());
    let listener = match bind(&path) {
        Ok(listener) => listener,
        Err(message) => {
            eprintln!("ckc: {message}");
            return ExitCode::FAILURE;
        }
    };
    eprintln!(
        "ckc serve: listening on {} (build {})",
        path.display(),
        identity.hash
    );
    if let Some(stdlib) = stdlib {
        prewarm(&stdlib);
    }
    watch_for_rebuild(identity.clone(), path.clone());
    let reason = accept_loop(&listener, &identity);
    // Drop the socket file on the way out so the next server binds cleanly rather
    // than inheriting a path that answers nothing. A signal-killed server cannot
    // run this, which is exactly why `bind` probes a pre-existing socket instead
    // of trusting its absence.
    drop(std::fs::remove_file(&path));
    eprintln!("ckc serve: {reason}");
    ExitCode::SUCCESS
}

/// Accept and answer transactions until the compiler underneath is replaced.
/// Returns the reason it stopped.
///
/// **One at a time.** The rebuild check runs between transactions, where it costs
/// one `stat`; a transaction in flight always completes against the compiler it
/// started on.
///
/// Concurrency is the next step and is deliberately not taken here. What it would
/// buy is real but narrow — a second caller's ~4 ms wait — and what it costs is
/// the one thing this slice exists to establish: that a resident transaction is
/// byte-identical to a fresh one. The precondition is that transactions share
/// nothing mutable. They very nearly do not: each takes its own `Interner`
/// (`load.rs` and `compile/mod.rs` both open with `Interner::new()`), and the
/// resident stdlib artifact is handed out as an `Arc` of a value nothing mutates
/// plus a per-transaction clone of the parsed closure (`matcher_eval::share`).
/// "Very nearly" is not a gate, so the move is: make the equivalence gate run
/// transactions concurrently, *then* spawn.
fn accept_loop(listener: &UnixListener, identity: &BuildIdentity) -> String {
    for incoming in listener.incoming() {
        if identity.rebuilt() {
            return format!(
                "`{}` was rebuilt — exiting so nothing runs against the compiler you replaced",
                identity.exe.display()
            );
        }
        match incoming {
            Ok(stream) => answer(stream, identity),
            // A failed accept is this connection's problem, not the server's: a
            // client that died mid-handshake must not take the compiler with it.
            Err(e) => eprintln!("ckc serve: could not accept a connection: {e}"),
        }
    }
    "the listener closed".to_owned()
}

/// Read one request off `stream`, run it, and write the response back.
///
/// Every failure here is *reported and dropped*: a malformed frame, a client that
/// hung up mid-request, an identity that does not match. None of them is a reason
/// to take the server down, and all of them are things a caller can cause.
fn answer(mut stream: UnixStream, identity: &BuildIdentity) {
    let request = match wire::read_request(&mut stream) {
        Ok(request) => request,
        Err(message) => {
            eprintln!("ckc serve: rejected a request: {message}");
            // Best-effort: tell the client why, if it is still listening.
            drop(wire::write_response(
                &mut stream,
                &Response::refused(&format!("malformed request: {message}")),
            ));
            return;
        }
    };
    let response = if request.identity == identity.hash {
        transaction(&request)
    } else {
        Response::refused(&format!(
            "this server is build {}, the client is build {} — refusing to answer for a \
             compiler that is not the caller's",
            identity.hash, request.identity
        ))
    };
    if let Err(e) = wire::write_response(&mut stream, &response) {
        eprintln!("ckc serve: could not answer a request: {e}");
    }
    drop(stream.flush());
}

/// Run one compilation transaction.
///
/// The paths arrive already canonicalized (the client does it, exactly as
/// `check_cmd` and `run_project` do locally), but "already canonical" is a claim
/// about another process, so the shapes it depends on are re-checked here rather
/// than assumed.
fn transaction(request: &Request) -> Response {
    if !request.app.is_dir() {
        return Response::refused(&format!(
            "`{}` is not a project directory — the resident compiler serves \
             project closures, not single files",
            request.app.display()
        ));
    }
    if !request.stdlib.is_dir() {
        return Response::refused(&format!(
            "the stdlib root `{}` is not a directory",
            request.stdlib.display()
        ));
    }
    match request.kind {
        Kind::Check => check(request),
        Kind::Object => object(request),
    }
}

/// The `check` transaction: the front end, rendered to the client's two streams
/// with the client's own style and cwd (`crate::check`).
fn check(request: &Request) -> Response {
    let text = crate::check::project_text(
        &request.app,
        &request.stdlib,
        request.traps,
        request.bold,
        &request.cwd,
    );
    Response::text(i32::from(!text.clean), text.stdout, text.stderr)
}

/// The `object` transaction: the app entry's emitted object bytes, or the
/// compile error rendered exactly as the local path renders it.
fn object(request: &Request) -> Response {
    let Some(opt) = ck_codegen::BackendOpt::from_flag(&request.opt) else {
        return Response::refused(&format!("`{}` is not a backend level", request.opt));
    };
    match crate::compile::compile_project_object(&request.app, &request.stdlib, opt) {
        Ok(artifact) => Response {
            code: 0,
            stdout: String::new(),
            stderr: String::new(),
            artifact,
        },
        // `run_cmd` prints a `RunError::Compile` as `{error}` and exits FAILURE;
        // the same text, produced by the same `Display`, arrives at the same
        // stream here.
        Err(error) => Response::text(1, String::new(), format!("{error}\n")),
    }
}

/// How often the watcher asks whether `ckc` has been rebuilt. One `stat` a
/// second: fast enough that a rebuild-then-run cycle never races it in practice,
/// and cheap enough that an idle server is indistinguishable from an idle process.
const WATCH_INTERVAL: Duration = Duration::from_secs(1);

/// Watch for a rebuild in the background, and exit when one lands.
///
/// The accept-time check alone would be a bug, not a safeguard: the default
/// socket path is **derived from the identity** (`identity.rs`), so the moment
/// `ckc` is rebuilt, every new client goes to a different path and this server
/// will never be accepted-into again. It would block in `accept()` forever,
/// holding the stdlib resident for a compiler that no longer exists. So the
/// question has to be asked on a clock, not on traffic.
///
/// The socket file is removed before exiting, so the successor binds cleanly at
/// its own path and this one leaves nothing behind.
fn watch_for_rebuild(identity: BuildIdentity, socket: PathBuf) {
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(WATCH_INTERVAL);
            if identity.rebuilt() {
                eprintln!(
                    "ckc serve: `{}` was rebuilt — exiting so nothing runs against the \
                     compiler you replaced",
                    identity.exe.display()
                );
                drop(std::fs::remove_file(&socket));
                // The listener thread is parked in `accept()` on a path no client
                // will use again; there is nothing to unwind and nothing to wait
                // for, so the process ends here.
                std::process::exit(0);
            }
        }
    });
}

/// Build the stdlib artifact **twice**, before any caller is waiting on it.
///
/// Twice is not a typo and not belt-and-braces. The memo's admission rule
/// (`matcher_eval.rs`) sights a key on its first build and stores the artifact on
/// its second — deliberately, so a one-compile process never pays to fill a memo
/// nothing will read. A resident process is the opposite case, so it pays both
/// costs up front and every transaction after this is a hit. Changing the
/// admission rule would be the other way to get here; that is a behaviour change
/// to a gated observable (`stdlib_artifact_builds`) and belongs to its own slice,
/// not to this one.
fn prewarm(stdlib: &Path) {
    let Ok(stdlib) = std::fs::canonicalize(stdlib) else {
        eprintln!(
            "ckc serve: could not resolve the stdlib root `{}` — warming lazily instead",
            stdlib.display()
        );
        return;
    };
    let started = Instant::now();
    let before = crate::matcher_eval::stdlib_artifact_builds();
    drop(crate::matcher_eval::build_matcher_and_claims(&stdlib));
    drop(crate::matcher_eval::build_matcher_and_claims(&stdlib));
    eprintln!(
        "ckc serve: stdlib resident after {} build(s) in {:.1?}",
        crate::matcher_eval::stdlib_artifact_builds() - before,
        started.elapsed()
    );
}

/// Bind `path`, clearing a socket left behind by a server that is no longer
/// there.
///
/// A socket file outliving its server is the ordinary outcome of `Ctrl-C`, so its
/// mere existence proves nothing. What proves something is whether anything
/// **answers**: a successful connect means a live server owns this path and this
/// one must not steal it; a refused connect means the file is a corpse and is
/// removed. Probing beats trusting the file, and beats an unconditional unlink,
/// which would let a second server silently displace a working one.
///
/// # Errors
/// A message naming the path and what went wrong.
fn bind(path: &Path) -> Result<UnixListener, String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("could not create `{}`: {e}", dir.display()))?;
    }
    if path.exists() {
        if UnixStream::connect(path).is_ok() {
            return Err(format!(
                "a `ckc serve` is already listening on {} — stop it, or pass a \
                 different `--socket`",
                path.display()
            ));
        }
        std::fs::remove_file(path).map_err(|e| {
            format!(
                "a dead socket is in the way at `{}` and could not be removed: {e}",
                path.display()
            )
        })?;
    }
    UnixListener::bind(path).map_err(|e| format!("could not bind `{}`: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A unique socket path for one test.
    fn scratch(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!("ck-serve-t-{}-{tag}.sock", std::process::id()))
    }

    /// A path with nothing at it binds.
    #[test]
    fn a_fresh_path_binds() {
        let path = scratch("fresh");
        drop(std::fs::remove_file(&path));
        let listener = bind(&path).expect("a fresh path binds");
        drop(listener);
        drop(std::fs::remove_file(&path));
    }

    /// A socket file left behind by a dead server is cleared, not treated as an
    /// occupied path — otherwise one `Ctrl-C` would make the default socket
    /// permanently unusable.
    #[test]
    fn a_dead_socket_is_cleared() {
        let path = scratch("dead");
        drop(std::fs::remove_file(&path));
        drop(UnixListener::bind(&path).expect("bind once"));
        // The listener is gone but the file is not: exactly the post-`Ctrl-C` state.
        assert!(path.exists(), "the socket file outlived its listener");
        let listener = bind(&path).expect("a dead socket is cleared and rebound");
        drop(listener);
        drop(std::fs::remove_file(&path));
    }

    /// A **live** server's socket is refused: probing must distinguish a corpse
    /// from an owner, or a second server would silently displace a working one
    /// and half the clients would talk to a listener nobody is reading.
    #[test]
    fn a_live_socket_is_refused() {
        let path = scratch("live");
        drop(std::fs::remove_file(&path));
        let held = bind(&path).expect("the first server binds");
        let err = bind(&path).expect_err("the second server is refused");
        assert!(
            err.contains("already listening"),
            "the refusal says a server owns it: {err}"
        );
        drop(held);
        drop(std::fs::remove_file(&path));
    }

    /// A transaction against a path that is not a project directory is refused by
    /// name — the server never guesses at a caller's paths.
    #[test]
    fn a_non_directory_app_is_refused() {
        let request = Request {
            identity: "0000000000000000".to_owned(),
            kind: Kind::Check,
            app: PathBuf::from("/definitely/not/here"),
            stdlib: PathBuf::from("/nor/here"),
            traps: false,
            opt: "speed".to_owned(),
            bold: false,
            cwd: PathBuf::from("/"),
        };
        let response = transaction(&request);
        assert_eq!(response.code, 1, "a refusal is a failure");
        assert!(
            response.stderr.contains("/definitely/not/here"),
            "the refusal names the path it refused: {}",
            response.stderr
        );
    }
}
