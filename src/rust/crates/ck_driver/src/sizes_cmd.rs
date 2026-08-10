//! The `ckc sizes` **command** — argument parsing and the CLI shell around
//! [`crate::compile::app_sizes`]. Split from `lib.rs` for the R3 file-LoC cap;
//! it holds no sizing knowledge at all, only the shape of the invocation and
//! which renderer the flags select.

use std::path::PathBuf;
use std::process::ExitCode;

use crate::{USAGE, compile, query, resolve_arg_path, resolve_stdlib};

/// The positional path, an optional `--stdlib <path>`, and the `--json` flag,
/// parsed from `sizes`' arguments (order-independent).
struct SizesArgs {
    path: PathBuf,
    stdlib: Option<PathBuf>,
    json: bool,
}

/// Parse `sizes`' arguments: one positional path plus the optional `--stdlib
/// <path>` and `--json` flags. A second positional, an unknown flag, or a
/// missing path is an error.
fn parse_sizes_args(args: &[String]) -> Result<SizesArgs, String> {
    let mut path: Option<PathBuf> = None;
    let mut stdlib: Option<PathBuf> = None;
    let mut json = false;
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--json" => json = true,
            "--stdlib" => {
                let value = iter.next().ok_or("`--stdlib` needs a path")?;
                stdlib = Some(PathBuf::from(value));
            }
            flag if flag.starts_with("--") => return Err(format!("unknown flag `{flag}`")),
            positional if path.is_none() => path = Some(PathBuf::from(positional)),
            extra => return Err(format!("unexpected argument `{extra}`")),
        }
    }
    Ok(SizesArgs {
        path: path.ok_or("`sizes` needs a path")?,
        stdlib,
        json,
    })
}

/// `ckc sizes <dir> [--json]` — report the compile-time-computed memory size of
/// every declaration in the app.
///
/// **No codegen and no container**: like `ckc check` it loads the closure and
/// analyses it; it never builds an object, links, or starts a container. A
/// project directory is required (the closure needs the stdlib injected). A
/// front-end diagnostic is a hard failure that prints the diagnostics and exits
/// non-zero — the query never emits a partial or invented tree.
pub(crate) fn sizes_cmd(args: &[String]) -> ExitCode {
    let parsed = match parse_sizes_args(args) {
        Ok(parsed) => parsed,
        Err(message) => {
            eprintln!("ckc: {message}\n\n{USAGE}");
            return ExitCode::FAILURE;
        }
    };
    let paths = resolve_arg_path(&parsed.path)
        .and_then(|path| Ok((path, resolve_arg_path(&resolve_stdlib(parsed.stdlib)?)?)));
    let (path, stdlib) = match paths {
        Ok(pair) => pair,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
    };
    if !path.is_dir() {
        eprintln!("ckc: `sizes` needs a project directory\n\n{USAGE}");
        return ExitCode::FAILURE;
    }
    match compile::app_sizes(&path, &stdlib) {
        Ok(tree) => {
            if parsed.json {
                print!("{}", query::to_json(compile::SIZES_GENERATOR, &tree));
            } else {
                print!("{}", query::to_text(&tree));
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
