//! `ckc run` and `ckc test` — the two verbs that compile an app and execute it
//! in the container.
//!
//! Split out of `lib.rs` (R3, the 862-line file cap). Both verbs consume
//! [`RunArgs`], so the struct, its parser, the parser's tests, and the `--mem`
//! arena report live together here rather than reaching across a module
//! boundary for each other. Reaches back into the root only for what every verb
//! shares — [`crate::USAGE`], [`crate::resolve_stdlib`],
//! [`crate::process_exit_code`].

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::{USAGE, compile, harness, process_exit_code, progress, resolve_stdlib, run, serve};

/// `ckc run <path>` — run in `container`, propagating the exit code. A `.ck`
/// *file* takes the single-file `main` path; a *directory* takes the project
/// closure path, which needs a stdlib root (`--stdlib`, `$CK_STDLIB`, or the
/// repo default).
pub(crate) fn run_cmd(args: &[String], container: &str, work_key: &str) -> ExitCode {
    let parsed = match parse_run_args(args) {
        Ok(parsed) => parsed,
        Err(message) => {
            eprintln!("ckc: {message}\n\n{USAGE}");
            return ExitCode::FAILURE;
        }
    };
    if parsed.path.is_dir() {
        let stdlib = match resolve_stdlib(parsed.stdlib) {
            Ok(stdlib) => stdlib,
            Err(message) => {
                eprintln!("{message}");
                return ExitCode::FAILURE;
            }
        };
        let outcome = if parsed.serve {
            match serve::socket_path(parsed.socket) {
                Ok(socket) => run::run_project_served(
                    &parsed.path,
                    &stdlib,
                    container,
                    work_key,
                    parsed.opt,
                    parsed.interactive,
                    &socket,
                ),
                Err(message) => {
                    eprintln!("ckc: {message}");
                    return ExitCode::FAILURE;
                }
            }
        } else {
            run::run_project(
                &parsed.path,
                &stdlib,
                container,
                work_key,
                parsed.opt,
                parsed.interactive,
            )
        };
        match outcome {
            Ok(outcome) => {
                let mut exit_code = outcome.exit_code;
                if parsed.mem {
                    let measured = run::measured_high_water(&outcome.work_dir);
                    let gate_held = print_mem_report(&parsed.path, &stdlib, measured);
                    exit_code = progress::mem_gate_exit_code(exit_code, gate_held);
                }
                process_exit_code(exit_code)
            }
            Err(error) => {
                eprintln!("{error}");
                ExitCode::FAILURE
            }
        }
    } else {
        match run::run_file(
            &parsed.path,
            container,
            work_key,
            parsed.opt,
            parsed.interactive,
        ) {
            Ok(outcome) => {
                if parsed.mem {
                    eprintln!(
                        "ckc: --mem: a single `.ck` file has no actor to size (project directory only)"
                    );
                }
                process_exit_code(outcome.exit_code)
            }
            Err(error) => {
                eprintln!("{error}");
                ExitCode::FAILURE
            }
        }
    }
}

/// The positional path plus an optional `--stdlib <path>` override, the `--mem`
/// arena-report flag, and the `--opt <none|speed>` backend level, parsed from the
/// `run`/`test` arguments (order-independent). `Debug` for the parser's tests.
#[derive(Debug)]
struct RunArgs {
    path: PathBuf,
    stdlib: Option<PathBuf>,
    mem: bool,
    /// The Cranelift `opt_level` for this compile (the `--opt` flag). Defaults to
    /// [`ck_codegen::BackendOpt::Speed`] — the 2026-07-18-validated strict
    /// improvement (owner ruling: the backend level is a flag, not a hardcode).
    opt: ck_codegen::BackendOpt,
    /// `--interactive` / `-i`: attach the driver's stdin to the container process
    /// so the app can read the terminal (owner decision 2026-07-20). **Default off**
    /// — every existing caller (the whole suite, the corpus stones) never passes it
    /// and so hits the identical historical null-stdin path.
    interactive: bool,
    /// `--serve`: get the object bytes from a resident `ckc serve` rather than
    /// compiling here. **Default off**, for the same reason `interactive` is: an
    /// unflagged `run` must take the identical path it always has. Linking and
    /// the container run stay in this process either way.
    serve: bool,
    /// `--socket <path>`: which server to compile on; else this build's derived path.
    socket: Option<PathBuf>,
}

/// Parse `run`/`test` arguments: one positional path, an optional `--stdlib
/// <path>`, the `--mem` flag (print the entry actor's calculated arena size vs
/// the measured high-water), `--opt <none|speed>` (the backend optimization
/// level, default `speed`), and `--interactive`/`-i` (attach the driver's stdin
/// so the app can read the terminal — default off). A second positional, an
/// unknown flag, an unknown `--opt` value, or a missing path is an error.
fn parse_run_args(args: &[String]) -> Result<RunArgs, String> {
    let mut path: Option<PathBuf> = None;
    let mut stdlib: Option<PathBuf> = None;
    let mut socket: Option<PathBuf> = None;
    let mut mem = false;
    let mut interactive = false;
    let mut serve = false;
    let mut opt = ck_codegen::BackendOpt::default();
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--mem" => mem = true,
            "--interactive" | "-i" => interactive = true,
            "--serve" => serve = true,
            "--stdlib" => {
                let value = iter.next().ok_or("`--stdlib` needs a path")?;
                stdlib = Some(PathBuf::from(value));
            }
            "--socket" => {
                let value = iter.next().ok_or("`--socket` needs a path")?;
                socket = Some(PathBuf::from(value));
            }
            "--opt" => {
                let value = iter
                    .next()
                    .ok_or("`--opt` needs a level (`none` or `speed`)")?;
                opt = ck_codegen::BackendOpt::from_flag(value)
                    .ok_or_else(|| format!("`--opt` expects `none` or `speed`, got `{value}`"))?;
            }
            flag if flag.starts_with("--") => return Err(format!("unknown flag `{flag}`")),
            positional if path.is_none() => path = Some(PathBuf::from(positional)),
            extra => return Err(format!("unexpected argument `{extra}`")),
        }
    }
    Ok(RunArgs {
        path: path.ok_or("`run` needs a path")?,
        stdlib,
        mem,
        opt,
        interactive,
        serve,
        socket,
    })
}

/// Print the `--mem` arena report: the entry actor's **calculated** per-actor
/// arena size (the FS5.0/5.1 static query) beside the run's **measured**
/// `ArenaHighWater`, and **gate** on it (`progress::reconcile`) — a
/// fully-bounded actor whose calculated size understates the measured one is a
/// hard failure (`CLAUDE.md` — a check that only warns is not a check); an
/// unbounded calculated size is printed AS unbounded and is not gated
/// (`docs/stdlib.md` §9.4/§9.5). Returns `true` when the caller should keep the
/// run's own exit code (the gate held, did not apply, or the size could not be
/// computed at all — a sizing failure is reported as a note, not a hard error:
/// the program already ran, so a failure to SIZE it never turns a successful
/// run into a failure; only a proven under-count does), `false` when the gate
/// failed and the caller must fail the run.
///
/// Both roots are canonicalized first, mirroring `run::run_project`: the loader
/// stores canonical file paths and the sizing query filters app-owned files by
/// `starts_with(app_root)`, so a relative argv path would honestly-but-uselessly
/// find no actor to size.
fn print_mem_report(app_root: &Path, stdlib_root: &Path, measured: Option<u64>) -> bool {
    let (Ok(app_root), Ok(stdlib_root)) = (
        std::fs::canonicalize(app_root),
        std::fs::canonicalize(stdlib_root),
    ) else {
        eprintln!("ckc: --mem: could not resolve the app or stdlib path to size");
        return true;
    };
    match compile::actor_arena_size(&app_root, &stdlib_root) {
        Ok(size) => progress::arena_report(&size, measured),
        Err(error) => {
            eprintln!("ckc: --mem: could not size the entry actor: {error}");
            true
        }
    }
}

/// `ckc test <dir>` — compile the app's `test fn`s, run them in `container`, and
/// reconcile the meta stream into a pass/fail report (P2.1). Exits non-zero if any
/// test failed (a failing soft assert fails the suite; the test still runs to
/// completion — non-fatal). A project directory is required (the test closure
/// needs the stdlib injected).
pub(crate) fn test_cmd(args: &[String], container: &str, work_key: &str) -> ExitCode {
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
    match run::run_tests(&parsed.path, &stdlib, container, work_key, parsed.opt) {
        Ok(outcome) => {
            let report = harness::reconcile(&outcome.events);
            print!("{}", report.render());
            let mut mem_gate_held = true;
            if parsed.mem {
                let measured = run::measured_high_water_in(&outcome.events);
                mem_gate_held = print_mem_report(&parsed.path, &stdlib, measured);
            }
            // The suite verdict is binary and blocking (`docs/testing.md`): a
            // single failing soft assert fails the run. Each verdict is the
            // body's own — `Test::run_one` dispatches through
            // `Floor::call_indirect` before it reads the failed flag.
            if report.all_passed() && mem_gate_held {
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Build the `Vec<String>` argv the parser consumes from string slices.
    fn argv(parts: &[&str]) -> Vec<String> {
        parts.iter().map(|s| (*s).to_owned()).collect()
    }

    /// The `--opt` flag defaults to the validated `Speed` level when absent —
    /// a plain `run <path>` compiles at the backend default (owner ruling,
    /// 2026-07-18).
    #[test]
    fn opt_flag_defaults_to_speed() {
        let parsed = parse_run_args(&argv(&["main.ck"])).expect("bare path parses");
        assert_eq!(parsed.opt, ck_codegen::BackendOpt::Speed);
    }

    /// `--opt none` is accepted and lowers the backend to the un-optimized level.
    #[test]
    fn opt_flag_none_is_accepted() {
        let parsed = parse_run_args(&argv(&["--opt", "none", "main.ck"])).expect("`--opt none`");
        assert_eq!(parsed.opt, ck_codegen::BackendOpt::None);
    }

    /// `--opt speed` names the default level explicitly.
    #[test]
    fn opt_flag_speed_is_accepted() {
        let parsed = parse_run_args(&argv(&["--opt", "speed", "main.ck"])).expect("`--opt speed`");
        assert_eq!(parsed.opt, ck_codegen::BackendOpt::Speed);
    }

    /// An unknown `--opt` value is a parse error that names the accepted
    /// spellings (rejected before any compile — the CLI cannot silently pick a
    /// level the user did not ask for).
    #[test]
    fn opt_flag_rejects_unknown_value() {
        let err = parse_run_args(&argv(&["--opt", "fast", "main.ck"]))
            .expect_err("`--opt fast` is rejected");
        assert!(err.contains("none"), "message names `none`: {err}");
        assert!(err.contains("speed"), "message names `speed`: {err}");
        assert!(err.contains("fast"), "message echoes the bad value: {err}");
    }

    /// `--opt` with no following value is a parse error, not a silent default.
    #[test]
    fn opt_flag_requires_a_value() {
        let err = parse_run_args(&argv(&["--opt"])).expect_err("`--opt` alone is rejected");
        assert!(err.contains("--opt"), "message names the flag: {err}");
    }

    /// `--interactive` is **default off**: a bare `run <path>` parses with
    /// `interactive == false`, so every existing caller hits the historical
    /// null-stdin path unchanged (owner decision 2026-07-20).
    #[test]
    fn interactive_flag_defaults_off() {
        let parsed = parse_run_args(&argv(&["main.ck"])).expect("bare path parses");
        assert!(
            !parsed.interactive,
            "interactive must default off so existing callers are byte-for-byte unchanged"
        );
    }

    /// `--interactive` and its `-i` alias both flip the flag on (they attach the
    /// driver's stdin to the container process at run time).
    #[test]
    fn interactive_flag_parses_long_and_short() {
        let long =
            parse_run_args(&argv(&["--interactive", "main.ck"])).expect("`--interactive` parses");
        assert!(long.interactive, "`--interactive` sets the flag");
        let short = parse_run_args(&argv(&["-i", "main.ck"])).expect("`-i` parses");
        assert!(short.interactive, "`-i` sets the flag");
    }
}
