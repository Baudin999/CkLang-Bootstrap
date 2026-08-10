//! `ckc serve` — the **resident compiler**.
//!
//! One long-lived process that holds the stdlib front-end artifact in memory and
//! runs one **compilation transaction** per request. A cold `ckc check` spends the
//! bulk of its ~20 ms reading, lexing, parsing, linking and type-checking a stdlib
//! that did not change; a resident process does that once, at startup, and every
//! transaction after it starts from the app's own files.
//!
//! # It is not a cache
//!
//! Nothing of the compiler's internal state is ever written down. There is no
//! serialization, therefore no format, therefore no format version, therefore no
//! staleness class and no codec dependency — which is what lets this exist at all
//! under the project's std-only rule (a measured, viable serde/bincode disk cache
//! was killed on exactly that rule). What is resident is a **live
//! `Arc<MatcherHarness>`**, the same value a fresh process would build, handed to
//! each transaction by the per-process memo `matcher_eval.rs` already owns.
//!
//! # The frame is the actor model
//!
//! The project already thinks in it: an actor is a runtime boundary, a unit of
//! deployment, and the discipline is *stop, swap, restart — the system stays up*.
//! A server is that boundary for the compiler. Which is why
//! [`identity`] exists: an actor that is silently running yesterday's code is the
//! failure mode the discipline is meant to prevent, so this one dies when `ckc` is
//! rebuilt rather than answering with a compiler its caller has already replaced.
//!
//! # What crosses the boundary
//!
//! A Unix domain socket (`std::os::unix::net` — `std`), one request and one
//! response per connection, framed by [`wire`]. Two transaction kinds:
//!
//! * **`check`** — the front end, answered as the two streams' exact bytes.
//! * **`object`** — the app entry's emitted object. The client links and runs it:
//!   the linker is a fresh subprocess holding no in-process state, so there is
//!   nothing for residency to give it, and keeping it client-side keeps the
//!   container, the work dir and the meta stream where the user is.
//!
//! # Equivalence is the whole property
//!
//! An artifact from a resident process must be **byte-identical** to one from a
//! fresh process. `tests/resident_equivalence.rs` gates that through direct
//! in-process calls; `tests/serve_equivalence.rs` gates it through this socket.
//! Its precondition is deterministic emission (`a224d90`): before that, a resident
//! process — one `RandomState` seed for its whole life — would have produced
//! self-consistent output that quietly differed from fresh-process output, and
//! every gate would have been green.

mod client;
mod identity;
mod server;
mod wire;

use std::path::PathBuf;
use std::process::ExitCode;

pub use client::{Answer, request_check, request_object};
pub use server::serve;

/// Where a `--serve` client should connect, and where `ckc serve` should bind:
/// an explicit `--socket <path>`, or the path this build's identity derives
/// (`<temp>/ck-serve/<identity>.sock`).
///
/// # Errors
/// A message naming why this process could not read its own identity — which is
/// fatal on both sides: a server that cannot tell when it is obsolete must not
/// start, and a client that cannot tell which server is its own must not connect.
pub fn socket_path(explicit: Option<PathBuf>) -> Result<PathBuf, String> {
    match explicit {
        Some(path) => Ok(path),
        None => Ok(identity::BuildIdentity::current()?.default_socket()),
    }
}

/// `ckc serve [--socket <path>] [--stdlib <path>]`, parsed. `Debug` for the
/// parser's own tests, matching `RunArgs`.
#[derive(Debug)]
pub struct ServeArgs {
    /// An explicit socket path, else this build's derived one.
    pub socket: Option<PathBuf>,
    /// The stdlib root to pre-warm against; `None` warms lazily on the first
    /// transactions instead.
    pub stdlib: Option<PathBuf>,
}

/// Parse `serve`'s arguments: `--socket <path>` and `--stdlib <path>`, both
/// optional, order-independent. A positional argument or an unknown flag is an
/// error — `serve` takes no path of its own.
///
/// # Errors
/// A message naming the offending argument.
pub fn parse_serve_args(args: &[String]) -> Result<ServeArgs, String> {
    let mut socket: Option<PathBuf> = None;
    let mut stdlib: Option<PathBuf> = None;
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--socket" => {
                let value = iter.next().ok_or("`--socket` needs a path")?;
                socket = Some(PathBuf::from(value));
            }
            "--stdlib" => {
                let value = iter.next().ok_or("`--stdlib` needs a path")?;
                stdlib = Some(PathBuf::from(value));
            }
            flag if flag.starts_with("--") => return Err(format!("unknown flag `{flag}`")),
            extra => return Err(format!("`serve` takes no path, got `{extra}`")),
        }
    }
    Ok(ServeArgs { socket, stdlib })
}

/// Write an answer's two streams to this process's own, and adopt its exit code
/// — the client half of "a served transaction is substitutable for a local one".
#[must_use]
pub fn adopt(answer: &Answer) -> ExitCode {
    print!("{}", answer.stdout);
    eprint!("{}", answer.stderr);
    #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
    // Reason: an exit status is the low 8 bits of the code by OS convention —
    // the same narrowing `crate::process_exit_code` documents.
    ExitCode::from((answer.code & 0xff) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build the `Vec<String>` argv the parser consumes.
    fn argv(parts: &[&str]) -> Vec<String> {
        parts.iter().map(|s| (*s).to_owned()).collect()
    }

    /// A bare `ckc serve` takes both defaults.
    #[test]
    fn serve_parses_bare() {
        let parsed = parse_serve_args(&argv(&[])).expect("`serve` alone parses");
        assert!(parsed.socket.is_none(), "no socket override");
        assert!(parsed.stdlib.is_none(), "no stdlib override");
    }

    /// Both overrides parse, in either order.
    #[test]
    fn serve_parses_both_overrides() {
        let parsed = parse_serve_args(&argv(&["--stdlib", "/lib", "--socket", "/s.sock"]))
            .expect("both flags parse");
        assert_eq!(parsed.socket.expect("socket"), PathBuf::from("/s.sock"));
        assert_eq!(parsed.stdlib.expect("stdlib"), PathBuf::from("/lib"));
    }

    /// `serve` has no positional argument — a stray path is a named error, never
    /// silently ignored.
    #[test]
    fn serve_rejects_a_positional() {
        let err = parse_serve_args(&argv(&["main.ck"])).expect_err("a positional is rejected");
        assert!(err.contains("main.ck"), "the message echoes it: {err}");
    }

    /// A flag with no value is an error, not a silent default.
    #[test]
    fn serve_rejects_a_valueless_flag() {
        let err = parse_serve_args(&argv(&["--socket"])).expect_err("`--socket` alone is rejected");
        assert!(err.contains("--socket"), "the message names it: {err}");
    }

    /// With no `--socket`, the path is derived from this build's identity — and
    /// derives the same twice, or a client could not find the server it just
    /// started.
    #[test]
    fn the_default_socket_is_derived_and_stable() {
        let first = socket_path(None).expect("derive a socket path");
        let second = socket_path(None).expect("derive it again");
        assert_eq!(first, second, "the derived socket path must be stable");
        assert!(
            first.extension().is_some_and(|e| e == "sock"),
            "the derived path names a socket: {}",
            first.display()
        );
    }

    /// An explicit `--socket` wins outright — that is what makes it useful for
    /// pointing a test (or two builds) at a path of their own choosing.
    #[test]
    fn an_explicit_socket_wins() {
        let chosen = PathBuf::from("/tmp/chosen.sock");
        assert_eq!(
            socket_path(Some(chosen.clone())).expect("explicit"),
            chosen,
            "an explicit socket path is used verbatim"
        );
    }
}
