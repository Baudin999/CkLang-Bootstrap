#![forbid(unsafe_code)]

//! CLI orchestration for the `ck` binary.
//!
//! Currently dispatches `ck --interactive`, which boots the runtime floor
//! ([`ck_rt`]) and drops into a REPL for spawning actors and observing the meta
//! substrate. See `docs/impl/runtime/substrate-and-supervisor.md`.

mod repl;

use std::process::ExitCode;

const USAGE: &str = "\
ck v0 — bootstrap compiler

usage:
  ck --interactive    boot the runtime floor and spawn actors interactively";

/// Entry point for the `ck` binary: parse argv and dispatch.
#[must_use]
pub fn run() -> ExitCode {
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("--interactive") => repl::run_interactive(),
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
