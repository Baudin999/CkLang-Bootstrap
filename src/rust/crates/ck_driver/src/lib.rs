#![forbid(unsafe_code)]

//! CLI orchestration for the `ck` binary.
//!
//! Dispatches three commands:
//! - `ck check <path>` — run the single-file front-end (lex, parse, link,
//!   resolve) over a `.ck` file and render its diagnostics.
//! - `ck run <path>` — compile `path`'s `main` (front-end → F1 → F2), link it,
//!   and run it inside the `ck` container, propagating the exit code (slice F3).
//! - `ck stop` — tear the container down.
//!
//! A leading `--container <name>` overrides the default container name `ck`
//! (`ck --container experiment run main.ck`). There is no in-process
//! interpreter — running a program is the codegen path (lowering → Cranelift →
//! object → container). See `docs/impl/runtime/README.md`.

pub mod app;
pub mod compile;
pub mod container;
pub mod link;
mod load;
pub mod meta;
pub mod run;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// The default container name when no `--container` override is given.
const DEFAULT_CONTAINER: &str = "ck";

const USAGE: &str = "\
ck v0 — bootstrap compiler

usage:
  ck check <path>            run the front-end over `path` and report diagnostics
  ck run <path>              compile `path` and run it in the `ck` container
  ck stop                    tear the `ck` container down

options:
  --container <name>         use container `name` instead of `ck` (place before
                             the subcommand: `ck --container x run main.ck`)";

/// Entry point for the `ck` binary: parse argv and dispatch.
#[must_use]
pub fn run() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    dispatch(&args)
}

/// Parse a leading `--container <name>` override, then dispatch the subcommand.
fn dispatch(args: &[String]) -> ExitCode {
    let mut container = DEFAULT_CONTAINER.to_owned();
    let mut rest = args;
    while let Some(first) = rest.first() {
        if first == "--container" {
            let Some(name) = rest.get(1) else {
                eprintln!("ck: `--container` needs a name\n\n{USAGE}");
                return ExitCode::FAILURE;
            };
            container.clone_from(name);
            rest = &rest[2..];
        } else {
            break;
        }
    }

    match rest.first().map(String::as_str) {
        Some("check") => check_cmd(&rest[1..]),
        Some("run") => run_cmd(&rest[1..], &container),
        Some("stop") => stop_cmd(&rest[1..], &container),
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

/// `ck check <path>`.
fn check_cmd(args: &[String]) -> ExitCode {
    let Some(path) = args.first().map(PathBuf::from) else {
        eprintln!("ck: `check` needs a path\n\n{USAGE}");
        return ExitCode::FAILURE;
    };
    if let Some(extra) = args.get(1) {
        eprintln!("ck: unexpected argument `{extra}`\n\n{USAGE}");
        return ExitCode::FAILURE;
    }
    check(&path)
}

/// `ck run <path>` — compile and run in `container`, propagating the exit code.
fn run_cmd(args: &[String], container: &str) -> ExitCode {
    let Some(path) = args.first().map(PathBuf::from) else {
        eprintln!("ck: `run` needs a path\n\n{USAGE}");
        return ExitCode::FAILURE;
    };
    match run::run_file(&path, container) {
        Ok(outcome) => process_exit_code(outcome.exit_code),
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

/// `ck stop` — tear the container down (best-effort; reports docker's error).
fn stop_cmd(args: &[String], container: &str) -> ExitCode {
    if let Some(extra) = args.first() {
        eprintln!("ck: unexpected argument `{extra}`\n\n{USAGE}");
        return ExitCode::FAILURE;
    }
    match container::stop(container) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("ck: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Map a program's `i32` exit code onto the process's `u8` exit status (the OS
/// only carries the low byte).
fn process_exit_code(code: i32) -> ExitCode {
    #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
    // Reason: an exit status is the low 8 bits of the program's code by OS
    // convention; the mask makes the narrowing explicit and lossless of intent.
    ExitCode::from((code & 0xff) as u8)
}

/// Run the single-file front-end over `path` and render any diagnostics. A clean
/// file reports clean and exits 0; diagnostics — or a non-diagnostic load
/// failure (unreadable file, no module declaration) — exit non-zero.
fn check(path: &Path) -> ExitCode {
    match app::load_diagnostics(path) {
        Err(message) => {
            eprint!("{message}");
            ExitCode::FAILURE
        }
        Ok((_src, diagnostics)) if diagnostics.is_empty() => {
            println!("ck: {} is clean", path.display());
            ExitCode::SUCCESS
        }
        Ok((_src, diagnostics)) => {
            let path_str = path.display().to_string();
            for diag in &diagnostics {
                eprint!("{}", ck_diag::render(diag, &path_str));
            }
            ExitCode::FAILURE
        }
    }
}
