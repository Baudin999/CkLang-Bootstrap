#![forbid(unsafe_code)]

//! CLI orchestration for the `ck` binary.
//!
//! Dispatches `ck check <path>`: run the single-file front-end (lex, parse,
//! link, resolve) over a `.ck` file and render its diagnostics. There is no
//! interactive spawn surface and no in-process interpreter — *running* a program
//! is the codegen path (lowering → Cranelift → object → run) via the
//! forthcoming `ck run` / `ck test`, which execute compiled binaries in the `ck`
//! container. See `docs/impl/runtime/README.md`.

pub mod app;
pub mod link;
mod load;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "\
ck v0 — bootstrap compiler

usage:
  ck check <path>    run the front-end over `path` and report diagnostics";

/// Entry point for the `ck` binary: parse argv and dispatch.
#[must_use]
pub fn run() -> ExitCode {
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("check") => {
            let Some(path) = args.next().map(PathBuf::from) else {
                eprintln!("ck: `check` needs a path\n\n{USAGE}");
                return ExitCode::FAILURE;
            };
            if let Some(extra) = args.next() {
                eprintln!("ck: unexpected argument `{extra}`\n\n{USAGE}");
                return ExitCode::FAILURE;
            }
            check(&path)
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
