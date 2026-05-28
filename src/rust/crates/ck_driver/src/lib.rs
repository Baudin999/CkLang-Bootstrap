#![forbid(unsafe_code)]

//! CLI orchestration for the `ck` binary.
//!
//! Currently dispatches `ck --interactive [path]`, which boots the runtime floor
//! ([`ck_rt`]) and drops into a REPL for spawning actors and observing the meta
//! substrate. With a path, the file's module is loaded so `spawn <Name>`
//! resolves against its actor decls (slice N8); without one, the REPL still
//! boots, and every `spawn` reports "no module loaded".
//! See `docs/impl/runtime/substrate-and-supervisor.md`.

pub mod app;
mod load;
mod repl;

use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "\
ck v0 — bootstrap compiler

usage:
  ck --interactive [path]    boot the runtime floor; optionally load `path` so
                             `spawn <Name>` resolves against its actor decls";

/// Entry point for the `ck` binary: parse argv and dispatch.
#[must_use]
pub fn run() -> ExitCode {
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("--interactive") => {
            let path = args.next().map(PathBuf::from);
            if let Some(extra) = args.next() {
                eprintln!("ck: unexpected argument `{extra}`\n\n{USAGE}");
                return ExitCode::FAILURE;
            }
            repl::run_interactive(path.as_deref())
        }
        Some(other) => {
            eprintln!("ck: unknown argument `{other}`\n\n{USAGE}");
            ExitCode::FAILURE
        }
        None => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
    }
}
