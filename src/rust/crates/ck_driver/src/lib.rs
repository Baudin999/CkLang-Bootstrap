#![forbid(unsafe_code)]

//! CLI orchestration for the `ckc` binary.
//!
//! Dispatches three commands:
//! - `ckc check <path>` — run the single-file front-end (lex, parse, link,
//!   resolve) over a `.ck` file and render its diagnostics.
//! - `ckc run <path>` — run `path` inside the `ckc` container, propagating the
//!   exit code (slice F3). A single `.ck` *file* compiles its `main`
//!   (front-end → F1 → F2); a *directory* is a project closure (app + injected
//!   stdlib), compiled through the cross-module front-end and auto-spawning its
//!   entry `actor` (order-5a). The stdlib root is `--stdlib <path>`, else the
//!   `CK_STDLIB` env var, else the repo `tests/corpus/stdlib` located next to
//!   the `ckc` executable (a bootstrap default; real packaging is later).
//! - `ckc stop` — tear the container down.
//!
//! A leading `--container <name>` overrides the default container name `ckc`
//! (`ckc --container experiment run main.ck`). There is no in-process
//! interpreter — running a program is the codegen path (lowering → Cranelift →
//! object → container). See `docs/impl/runtime/README.md`.

pub mod app;
pub mod compile;
pub mod container;
mod dispatch;
pub mod harness;
pub mod link;
mod load;
pub mod meta;
pub mod progress;
pub mod run;
mod user_fns;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// The default container name when no `--container` override is given.
const DEFAULT_CONTAINER: &str = "ckc";

const USAGE: &str = "\
ckc v0 — bootstrap compiler

usage:
  ckc check <path>           run the front-end over `path` and report diagnostics
  ckc run <path>             run `path` in the `ckc` container — a `.ck` file, or a
                             project directory (app + stdlib closure)
  ckc test <dir>             compile + run the app's `test fn`s in the container and
                             report pass/fail (reconciled from the meta stream)
  ckc stop                   tear the `ckc` container down

options:
  --container <name>         use container `name` instead of `ckc` (place before
                             the subcommand: `ckc --container x run main.ck`)
  --stdlib <path>            stdlib root for a directory run (else $CK_STDLIB,
                             else the repo `tests/corpus/stdlib` beside `ckc`)";

/// Entry point for the `ckc` binary: parse argv and dispatch.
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
                eprintln!("ckc: `--container` needs a name\n\n{USAGE}");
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
        Some("test") => test_cmd(&rest[1..], &container),
        Some("stop") => stop_cmd(&rest[1..], &container),
        Some(other) => {
            eprintln!("ckc: unknown argument `{other}`\n\n{USAGE}");
            ExitCode::FAILURE
        }
        None => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
    }
}

/// `ckc check <path>`.
fn check_cmd(args: &[String]) -> ExitCode {
    let Some(path) = args.first().map(PathBuf::from) else {
        eprintln!("ckc: `check` needs a path\n\n{USAGE}");
        return ExitCode::FAILURE;
    };
    if let Some(extra) = args.get(1) {
        eprintln!("ckc: unexpected argument `{extra}`\n\n{USAGE}");
        return ExitCode::FAILURE;
    }
    check(&path)
}

/// `ckc run <path>` — run in `container`, propagating the exit code. A `.ck`
/// *file* takes the single-file `main` path; a *directory* takes the project
/// closure path, which needs a stdlib root (`--stdlib`, `$CK_STDLIB`, or the
/// repo default).
fn run_cmd(args: &[String], container: &str) -> ExitCode {
    let parsed = match parse_run_args(args) {
        Ok(parsed) => parsed,
        Err(message) => {
            eprintln!("ckc: {message}\n\n{USAGE}");
            return ExitCode::FAILURE;
        }
    };
    let result = if parsed.path.is_dir() {
        match resolve_stdlib(parsed.stdlib) {
            Ok(stdlib) => run::run_project(&parsed.path, &stdlib, container),
            Err(message) => {
                eprintln!("{message}");
                return ExitCode::FAILURE;
            }
        }
    } else {
        run::run_file(&parsed.path, container)
    };
    match result {
        Ok(outcome) => process_exit_code(outcome.exit_code),
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

/// The positional path plus an optional `--stdlib <path>` override, parsed from
/// the `run` subcommand's arguments (order-independent).
struct RunArgs {
    path: PathBuf,
    stdlib: Option<PathBuf>,
}

/// Parse `run`'s arguments: one positional path and an optional `--stdlib
/// <path>`. A second positional, an unknown flag, or a missing path is an error.
fn parse_run_args(args: &[String]) -> Result<RunArgs, String> {
    let mut path: Option<PathBuf> = None;
    let mut stdlib: Option<PathBuf> = None;
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--stdlib" => {
                let value = iter.next().ok_or("`--stdlib` needs a path")?;
                stdlib = Some(PathBuf::from(value));
            }
            flag if flag.starts_with("--") => return Err(format!("unknown flag `{flag}`")),
            positional if path.is_none() => path = Some(PathBuf::from(positional)),
            extra => return Err(format!("unexpected argument `{extra}`")),
        }
    }
    Ok(RunArgs {
        path: path.ok_or("`run` needs a path")?,
        stdlib,
    })
}

/// Resolve the stdlib root for a directory run: an explicit `--stdlib` override
/// wins, else `$CK_STDLIB`, else the repo `tests/corpus/stdlib` located beside
/// the `ckc` executable (the bootstrap default — real stdlib packaging is later).
fn resolve_stdlib(override_path: Option<PathBuf>) -> Result<PathBuf, String> {
    if let Some(path) = override_path {
        return Ok(path);
    }
    if let Ok(env) = std::env::var("CK_STDLIB") {
        return Ok(PathBuf::from(env));
    }
    default_stdlib().ok_or_else(|| {
        "ckc: could not locate the bootstrap stdlib; pass `--stdlib <path>` or set `CK_STDLIB`"
            .to_owned()
    })
}

/// Walk up from the `ckc` executable to the repo's `tests/corpus/stdlib`, the
/// bootstrap stdlib location (`ckc` lives at `<repo>/src/rust/target/.../ckc`).
/// Returns `None` outside a repo checkout, where the caller must be explicit.
fn default_stdlib() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.ancestors()
        .map(|dir| dir.join("tests").join("corpus").join("stdlib"))
        .find(|candidate| candidate.is_dir())
}

/// `ckc test <dir>` — compile the app's `test fn`s, run them in `container`, and
/// reconcile the meta stream into a pass/fail report (P2.1). Exits non-zero if any
/// test failed (a failing soft assert fails the suite; the test still runs to
/// completion — non-fatal). A project directory is required (the test closure
/// needs the stdlib injected).
fn test_cmd(args: &[String], container: &str) -> ExitCode {
    let parsed = match parse_run_args(args) {
        Ok(parsed) => parsed,
        Err(message) => {
            eprintln!("ckc: {message}\n\n{USAGE}");
            return ExitCode::FAILURE;
        }
    };
    if !parsed.path.is_dir() {
        eprintln!("ckc: `test` needs a project directory\n\n{USAGE}");
        return ExitCode::FAILURE;
    }
    let stdlib = match resolve_stdlib(parsed.stdlib) {
        Ok(stdlib) => stdlib,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
    };
    match run::run_tests(&parsed.path, &stdlib, container) {
        Ok(outcome) => {
            let report = harness::reconcile(&outcome.events);
            print!("{}", report.render());
            if report.all_passed() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

/// `ckc stop` — tear the container down (best-effort; reports docker's error).
fn stop_cmd(args: &[String], container: &str) -> ExitCode {
    if let Some(extra) = args.first() {
        eprintln!("ckc: unexpected argument `{extra}`\n\n{USAGE}");
        return ExitCode::FAILURE;
    }
    match container::stop(container) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("ckc: {error}");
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
            println!("ckc: {} is clean", path.display());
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
