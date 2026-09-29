#![forbid(unsafe_code)]

//! CLI orchestration for the `ckc` binary.
//!
//! Dispatches three commands:
//! - `ckc check <path>` — run the front-end and render its diagnostics. A `.ck`
//!   *file* takes the single-file front-end (lex, parse, link, resolve); a
//!   *directory* takes the project-closure front-end (app + injected stdlib, so
//!   cross-module and floor refs resolve) — the *same* `closure_load` the `run`
//!   path and the corpus `trap.md` harness share, so the three cannot diverge.
//!   `--traps` emits the diagnostics as `trap.md` blocks (`### <File>` + a
//!   ```` ```trap ```` fence) through the same `diagnostics_to_traps` converter
//!   the reconcile gate reads.
//! - `ckc sizes <dir> [--json]` — report the compile-time-computed memory size
//!   of every declaration in the app. It loads the closure, type-checks it,
//!   lowers each body to Floor IR to see what it allocates, and folds the
//!   existing `ck_types::arena_size` / `ck_lower::arena` laws over each
//!   declaration ([`compile::app_sizes`]); it never emits an object, links, or
//!   runs anything. `--json` emits the machine-readable tree ([`query`]) instead
//!   of the indented text report. The command shell is `sizes_cmd.rs`.
//! - `ckc run <path>` — run `path` inside the `ckc` container, propagating the
//!   exit code (slice F3). A single `.ck` *file* compiles its `main`
//!   (front-end → F1 → F2); a *directory* is a project closure (app + injected
//!   stdlib), compiled through the cross-module front-end and auto-spawning its
//!   entry `actor` (order-5a). The stdlib root is `--stdlib <path>`, else the
//!   `CK_STDLIB` env var, else the repo `tests/corpus/stdlib` located next
//!   to the `ckc` executable (a bootstrap default; real packaging is later).
//! - `ckc stop` — tear the container down.
//!
//! A leading `--container <name>` overrides the default container name `ckc`
//! (`ckc --container experiment run main.ck`); a leading `--work <key>` overrides
//! this run's `/work/<key>/` subdir of the bind-mount (default: the container
//! name). Decoupling the subdir from the container is what lets many runs — the
//! `cargo test` container gates — share ONE long-lived container while staying
//! isolated (each links its own binary and reads its own `meta.stream` in its own
//! subdir). There is no in-process interpreter — running a program is the codegen
//! path (lowering → Cranelift → object → container). See
//! `docs/impl/runtime/README.md`.

pub mod app;
pub mod check;
pub mod compile;
mod config;
pub mod container;
mod disassemble;
mod dispatch;
pub mod door;
mod effect_rows;
pub mod harness;
/// `init` at build time: run the root `config` names and write its answer
/// below the fence in `project.ck` (`docs/12-init.md`).
pub mod init;
/// The roster ↔ provider-actor join (owner rulings #31/#38): which declared
/// instance a stateful provider's operations resolve to.
mod instances;
pub mod link;
/// The driver's exotic-literal matcher — the `ck_lex` capability that turns an
/// app's `#12121200` into a `TypedLit` token (`plan_literals` §5, slice 8d-i).
pub mod literal_lex;
mod load;
pub mod matcher_eval;
pub mod meta;
mod outcome;
pub mod progress;
/// The compiler's host-tooling read/query surface (`ckc sizes` is query #1):
/// the generic labelled-tree node, its JSON + text renderers, the fixed
/// envelope, and the front-end precondition every query shares.
pub mod query;
pub mod run;
mod run_cmd;
pub mod serve;
mod sizes_cmd;
mod user_fns;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// The default container name when no `--container` override is given.
const DEFAULT_CONTAINER: &str = "ckc";

pub(crate) const USAGE: &str = "\
ckc v0 — bootstrap compiler

usage:
  ckc check <path> [--traps] run the front-end over `path` and report diagnostics
             [--serve]       — a `.ck` file, or a project directory (app + stdlib
                             closure). `--traps` emits `trap.md` blocks instead.
                             `--serve` routes the check through a running
                             `ckc serve` instead of compiling in this process.
  ckc sizes <dir> [--json]   report the compile-time-computed memory size of every
                             declaration in the app — records, actors (state /
                             call stack / mailbox), `data`, `type`/`newtype`, and
                             each fn's frame + deepest call chain. Front-end only
                             (no container run). A type with no static bound is
                             reported AS unbounded, never given a number.
                             `--json` emits the machine-readable tree instead of
                             the indented text report.
  ckc build <path>           compile + link `path` freestanding and write the binary
            [-o <out>]       to `out` (default: the app's stem in the cwd). No
            [--opt <level>]  container, nothing is run: the verb that lets a batch
                             runner get N binaries into a mount and then exec them
                             all in ONE `docker exec`. When `project.ck`'s
                             `config` names `init`, `build` (and `run`) first
                             run it in the project directory and write what it
                             returns below the fence (docs/12-init.md).
  ckc outcome <dir>...       print one ROW per app: how far the compiler got with it
            [--entry test]   and what it produced there — the `# capability`
            [--opt <level>]  vocabulary the compiler states about itself:
                               typecheck: E0706, E0708 | lower: WithMutTarget |
                               monomorphize: NoInstantiation |
                               codegen: Unsupported | init: 101 | runs: 42 |
                               tests: 2 passed, 1 failed
                             `--entry test` asks `ckc test` instead of `ckc run`
                             (`run` is the unwritable default). Runs the linked
                             binary on the HOST, not in the container. A stage
                             with no outcome form is an error, never a guess.
                             MANY apps per call on purpose: the stdlib artifact is
                             memoized per process, so one app per process pays a
                             cold stdlib build every time.
  ckc run <path> [--mem]     run `path` in the `ckc` container — a `.ck` file, or a
             [--opt <level>] project directory (app + stdlib closure). `--mem`
             [--interactive] prints AND GATES the entry actor's calculated arena
             [--serve]       size vs the measured high-water (project directory
                             only; see `--mem` below).
                             `--interactive`/`-i` attaches your stdin so the app
                             can read the terminal. `--serve` compiles through a
                             running `ckc serve`; this process still links and runs.
  ckc serve [--socket <p>]   run the resident compiler: one long-lived process
            [--stdlib <p>]   holding the stdlib artifact in memory, one compilation
                             transaction per request over a Unix socket. Exits when
                             the `ckc` binary is rebuilt.
                             NO SOCKET PLUMBING IS NEEDED: both `serve` and
                             `--serve` default to the SAME path,
                             /tmp/ck-serve/<build-id>.sock, derived from this
                             binary's build identity — so
                               ckc serve --stdlib <p> &
                               ckc run <app> --serve
                             just connects, and a rebuilt compiler gets a new id
                             rather than reaching a stale server. Pass --socket
                             only to run two servers on one build.
                             Batch shape (compiling many apps against one stdlib):
                             start ONE server, then pass `--serve` per app — the
                             stdlib is parsed once, not once per app.
  ckc test <dir> [--mem]     compile + run the app's `test fn`s in the container and
             [--opt <level>] report pass/fail (reconciled from the meta stream);
                             `--mem` adds the calculated-vs-measured arena report
  ckc stop                   tear the `ckc` container down
  ckc disassemble <path>     compile + link `path` freestanding (no container run)
             [query]         and print the emitted ELF's disassembly; with `query`,
             [--opt <level>] only the function(s) whose symbol contains it
                             (case-insensitive) — a no-match query lists the
                             available symbols and exits non-zero

options:
  --container <name>         use container `name` instead of `ckc` (place before
                             the subcommand: `ckc --container x run main.ck`)
  --work <key>               run in the `/work/<key>/` subdir of the bind-mount
                             (defaults to the container name); lets runs share one
                             container while staying isolated
  --stdlib <path>            stdlib root for a directory run/check (else $CK_STDLIB,
                             else the repo `tests/corpus/stdlib` beside `ckc`)
  --opt <none|speed>         with `run`/`test`, the Cranelift backend optimization
                             level (default `speed` — the validated strict
                             improvement; `none` turns the backend mid-end off)
  --traps                    with `check`, print diagnostics as `trap.md` blocks
                             (`### <File>` + a ```trap fence), ready to paste
  --mem                      with `run`/`test`, print the entry actor's calculated
                             per-actor arena size beside the measured high-water
                             AND GATE on it: a fully-bounded actor whose
                             calculated size understates the measured one fails
                             the run (honest: an unbounded actor prints its
                             unbounded components instead and is not gated)
  --interactive, -i          with `run`, attach the driver's stdin to the container
                             process so the app can read the terminal (fd 0);
                             default off — every non-interactive run keeps the
                             historical null-stdin path unchanged
  --serve                    with `check`/`run`, run the compilation transaction on
                             a resident `ckc serve` instead of in this process;
                             default off — without it the in-process path is
                             byte-for-byte what it always was
  --socket <path>            the `ckc serve` socket to bind (`serve`) or connect to
                             (`--serve`); defaults to a path derived from this
                             `ckc` binary's own build identity, so a rebuilt
                             compiler cannot reach a stale server";

/// Entry point for the `ckc` binary: parse argv and dispatch.
#[must_use]
pub fn run() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    dispatch(&args)
}

/// Parse leading `--container <name>` / `--work <key>` overrides, then dispatch
/// the subcommand. `--work` names this run's subdir of the bind-mount root
/// (`/work/<key>/`), decoupled from the container so many runs can share ONE
/// container while staying isolated; it defaults to the container name (the
/// single-container, one-subdir-per-name behavior a plain `ckc run` still sees).
fn dispatch(args: &[String]) -> ExitCode {
    let mut container = DEFAULT_CONTAINER.to_owned();
    let mut work: Option<String> = None;
    let mut rest = args;
    while let Some(first) = rest.first() {
        match first.as_str() {
            "--container" => {
                let Some(name) = rest.get(1) else {
                    eprintln!("ckc: `--container` needs a name\n\n{USAGE}");
                    return ExitCode::FAILURE;
                };
                container.clone_from(name);
                rest = &rest[2..];
            }
            "--work" => {
                let Some(key) = rest.get(1) else {
                    eprintln!("ckc: `--work` needs a key\n\n{USAGE}");
                    return ExitCode::FAILURE;
                };
                work = Some(key.clone());
                rest = &rest[2..];
            }
            _ => break,
        }
    }
    let work_key = work.unwrap_or_else(|| container.clone());

    match rest.first().map(String::as_str) {
        Some("check") => check_cmd(&rest[1..]),
        Some("sizes") => sizes_cmd::sizes_cmd(&rest[1..]),
        Some("build") => build_cmd(&rest[1..]),
        Some("outcome") => outcome::outcome_cmd(&rest[1..]),
        Some("run") => run_cmd::run_cmd(&rest[1..], &container, &work_key),
        Some("test") => run_cmd::test_cmd(&rest[1..], &container, &work_key),
        Some("serve") => serve_cmd(&rest[1..]),
        Some("stop") => stop_cmd(&rest[1..], &container),
        Some("disassemble") => disassemble::disassemble_cmd(&rest[1..], USAGE),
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

/// `ckc check <path> [--traps]` — render the front-end's diagnostics. A `.ck`
/// *file* takes the single-file front-end; a *directory* takes the project-closure
/// front-end (app + stdlib, resolving cross-module refs) via the same
/// `closure_load` the `run` path and the `trap.md` harness share. `--traps` emits
/// `trap.md` blocks instead of rendered diagnostics.
///
/// The positional path (and, for a directory, the stdlib root) is resolved
/// against the process cwd (**canonicalized**) before anything downstream sees
/// it — mirroring `run_cmd`'s existing `run::run_project`/`run_tests` guard
/// (debt #58). Without this, a directory argument spelled with a `.`/`./`
/// component normalizes differently than the loader's own lexical
/// `ck_load::normalize`, so the closure's `starts_with(app_root)` file
/// attribution silently matches nothing: `ckc check <relative-path>` would load
/// zero app-owned files and print "is clean" over an empty closure rather than
/// the real diagnostics the absolute-path spelling reports. A path that does
/// not canonicalize (most often: it does not exist) is a hard error naming
/// exactly what was passed.
fn check_cmd(args: &[String]) -> ExitCode {
    let parsed = match parse_check_args(args) {
        Ok(parsed) => parsed,
        Err(message) => {
            eprintln!("ckc: {message}\n\n{USAGE}");
            return ExitCode::FAILURE;
        }
    };
    let path = match resolve_arg_path(&parsed.path) {
        Ok(path) => path,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
    };
    if !path.is_dir() {
        return check_file(&path, parsed.traps);
    }
    let stdlib = match resolve_stdlib(parsed.stdlib).and_then(|s| resolve_arg_path(&s)) {
        Ok(stdlib) => stdlib,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
    };
    if parsed.serve {
        return served_check(&path, &stdlib, parsed.traps, parsed.socket);
    }
    check_project(&path, &stdlib, parsed.traps)
}

/// `ckc check <dir> --serve` — run the check as a transaction on a resident
/// compiler and adopt its answer verbatim. No fallback: if no server is
/// listening, that is the error, not a reason to quietly compile locally (see
/// `serve::client`).
fn served_check(dir: &Path, stdlib: &Path, traps: bool, socket: Option<PathBuf>) -> ExitCode {
    // This process's own stderr style, sampled at the same edge `check_project`
    // samples it and for the same reason: it is a property of the terminal the
    // answer lands in, and the server has no way to observe it.
    let bold = matches!(load::stderr_style(), ck_diag::Style::Bold);
    let answer = serve::socket_path(socket)
        .and_then(|socket| serve::request_check(&socket, dir, stdlib, traps, bold));
    match answer {
        Ok(answer) => serve::adopt(&answer),
        Err(message) => {
            eprintln!("ckc: {message}");
            ExitCode::FAILURE
        }
    }
}

/// `ckc serve` — run the resident compiler (`serve`). The stdlib root it
/// pre-warms against resolves exactly as a `check`/`run` would resolve it, so a
/// server and the clients that will use it agree on which stdlib is "the" stdlib
/// without anyone having to say so twice.
fn serve_cmd(args: &[String]) -> ExitCode {
    let parsed = match serve::parse_serve_args(args) {
        Ok(parsed) => parsed,
        Err(message) => {
            eprintln!("ckc: {message}\n\n{USAGE}");
            return ExitCode::FAILURE;
        }
    };
    let stdlib = match resolve_stdlib(parsed.stdlib) {
        Ok(stdlib) => Some(stdlib),
        // A server with no locatable stdlib is still a useful server: it warms
        // lazily off whatever root its first transactions name.
        Err(message) => {
            eprintln!("{message}");
            eprintln!("ckc serve: starting without a pre-warmed stdlib");
            None
        }
    };
    serve::serve(parsed.socket, stdlib)
}

/// Resolve a CLI-supplied path argument to its canonical, absolute form against
/// the process's current working directory — the same guard `run`/`test`
/// already apply (`run::run_project`'s and `run::run_tests`' own
/// `canonicalize`, documented there). Every path-shaped positional argument
/// this driver accepts funnels through here before it reaches a closure load,
/// so a relative spelling and its absolute equivalent always name the identical
/// filesystem entity to every downstream `starts_with(app_root)` attribution.
///
/// # Errors
/// A message naming the offending path when it does not canonicalize (most
/// often: it does not exist) — a hard error, never a silently empty run.
pub(crate) fn resolve_arg_path(path: &Path) -> Result<PathBuf, String> {
    std::fs::canonicalize(path)
        .map_err(|source| format!("ckc: could not resolve `{}`: {source}", path.display()))
}

/// The positional path, an optional `--stdlib <path>`, the `--traps` flag, and
/// the `--serve`/`--socket` resident-compiler routing, parsed from `check`'s
/// arguments (order-independent).
struct CheckArgs {
    path: PathBuf,
    stdlib: Option<PathBuf>,
    traps: bool,
    /// `--serve`: run this check as a transaction on a resident `ckc serve`
    /// instead of in this process. **Default off** — without it the check takes
    /// the identical in-process path it always has.
    serve: bool,
    /// `--socket <path>`: which server to talk to; else this build's derived path.
    socket: Option<PathBuf>,
}

/// Parse `check`'s arguments: one positional path, an optional `--stdlib <path>`
/// (used only for a directory), the `--traps` flag, and the `--serve` /
/// `--socket <path>` pair. A second positional, an unknown flag, or a missing
/// path is an error.
fn parse_check_args(args: &[String]) -> Result<CheckArgs, String> {
    let mut path: Option<PathBuf> = None;
    let mut stdlib: Option<PathBuf> = None;
    let mut socket: Option<PathBuf> = None;
    let mut traps = false;
    let mut serve = false;
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--traps" => traps = true,
            "--serve" => serve = true,
            "--stdlib" => {
                let value = iter.next().ok_or("`--stdlib` needs a path")?;
                stdlib = Some(PathBuf::from(value));
            }
            "--socket" => {
                let value = iter.next().ok_or("`--socket` needs a path")?;
                socket = Some(PathBuf::from(value));
            }
            flag if flag.starts_with("--") => return Err(format!("unknown flag `{flag}`")),
            positional if path.is_none() => path = Some(PathBuf::from(positional)),
            extra => return Err(format!("unexpected argument `{extra}`")),
        }
    }
    Ok(CheckArgs {
        path: path.ok_or("`check` needs a path")?,
        stdlib,
        traps,
        serve,
        socket,
    })
}

/// The positional path, `-o <out>`, an optional `--stdlib <path>`, and
/// `--opt <level>`, parsed from `build`'s arguments (order-independent).
#[derive(Debug)]
struct BuildArgs {
    path: PathBuf,
    /// Where the emitted binary goes. `None` means the app's stem in the cwd,
    /// the `cc`-style default.
    out: Option<PathBuf>,
    stdlib: Option<PathBuf>,
    /// The Cranelift `opt_level`, as for `run`/`test`/`disassemble`.
    opt: ck_codegen::BackendOpt,
}

/// `ckc build <path> [-o <out>]` — compile + link freestanding, and stop.
///
/// The verb `ckc` was missing: produce a runnable binary **without** running
/// it. `run` compiles, links and `docker exec`s as one act, so a harness that
/// wants N binaries in a mount — the shape that turns N container round-trips
/// into one batch — could not ask for them. Every batch runner in this repo
/// was therefore written in Rust against `compile::` and `link::` directly,
/// and no such runner can ever be pointed at `ckc.ck`: it observes the
/// compiler through a Rust API that dies with Rust (Law 5). Through this verb
/// the same batch is a shell script, and the oracle outlives the
/// implementation.
///
/// `disassemble` already proved the path is there — it is `run` minus the
/// container `exec`. This is that path with the binary **kept** instead of
/// disassembled.
///
/// It emits exactly the file `-o` names and nothing else: the object handed to
/// the linker is removed afterwards, because `ckc build -o x` producing both
/// `x` and `x.o` would make this verb's output depend on how the linker stages
/// its inputs.
fn build_cmd(args: &[String]) -> ExitCode {
    let parsed = match parse_build_args(args) {
        Ok(parsed) => parsed,
        Err(message) => {
            eprintln!("ckc: {message}\n\n{USAGE}");
            return ExitCode::FAILURE;
        }
    };
    let path = match resolve_arg_path(&parsed.path) {
        Ok(path) => path,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
    };

    // The SAME compile entry `run` and `disassemble` take: a directory is a
    // project closure (and needs the stdlib root), a `.ck` file compiles its
    // `main`. Nothing here is a second compilation mode.
    let object = if path.is_dir() {
        let stdlib = match resolve_stdlib(parsed.stdlib).and_then(|s| resolve_arg_path(&s)) {
            Ok(stdlib) => stdlib,
            Err(message) => {
                eprintln!("{message}");
                return ExitCode::FAILURE;
            }
        };
        // `init` runs first, so `main` compiles against the fence it writes.
        if let Err(error) = init::settle_and_echo(&path, &stdlib, parsed.opt) {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
        compile::compile_project_object(&path, &stdlib, parsed.opt)
    } else {
        compile::compile_main_object(&path, parsed.opt)
    };
    let object = match object {
        Ok(object) => object,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };

    let Some(crt) = link::find_crt() else {
        eprintln!(
            "ckc: the freestanding crt `ck_start.o` was not found next to `ckc` — rebuild `ck_driver`"
        );
        return ExitCode::FAILURE;
    };

    let out = parsed.out.unwrap_or_else(|| {
        PathBuf::from(
            path.file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or("program"),
        )
    });
    let (dir, name) = match (out.parent(), out.file_name().and_then(|n| n.to_str())) {
        // A bare `-o name` has an empty parent, which is the cwd.
        (Some(dir), Some(name)) if dir.as_os_str().is_empty() => (Path::new("."), name),
        (Some(dir), Some(name)) => (dir, name),
        _ => {
            eprintln!("ckc: `-o` needs a file path, got `{}`", out.display());
            return ExitCode::FAILURE;
        }
    };
    if let Err(error) = std::fs::create_dir_all(dir) {
        eprintln!("ckc: could not create `{}`: {error}", dir.display());
        return ExitCode::FAILURE;
    }

    match link::link_executable_freestanding_at(&object, &crt, dir, name) {
        Ok(binary) => {
            let _ = std::fs::remove_file(dir.join(format!("{name}.o")));
            debug_assert!(
                binary.is_file(),
                "the linker reported a binary it did not write"
            );
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("ckc: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Parse `build`'s arguments: one positional path, `-o`/`--out <path>`, an
/// optional `--stdlib <path>` (used only for a directory), and `--opt
/// <none|speed>`. A second positional, an unknown flag, an unknown `--opt`
/// value, or a missing path is an error.
fn parse_build_args(args: &[String]) -> Result<BuildArgs, String> {
    let mut path: Option<PathBuf> = None;
    let mut out: Option<PathBuf> = None;
    let mut stdlib: Option<PathBuf> = None;
    let mut opt = ck_codegen::BackendOpt::default();
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "-o" | "--out" => {
                let value = iter.next().ok_or("`-o` needs a path")?;
                out = Some(PathBuf::from(value));
            }
            "--stdlib" => {
                let value = iter.next().ok_or("`--stdlib` needs a path")?;
                stdlib = Some(PathBuf::from(value));
            }
            "--opt" => {
                let value = iter
                    .next()
                    .ok_or("`--opt` needs a level (`none` or `speed`)")?;
                opt = ck_codegen::BackendOpt::from_flag(value)
                    .ok_or_else(|| format!("`--opt` expects `none` or `speed`, got `{value}`"))?;
            }
            flag if flag.starts_with('-') => return Err(format!("unknown flag `{flag}`")),
            positional if path.is_none() => path = Some(PathBuf::from(positional)),
            extra => return Err(format!("unexpected argument `{extra}`")),
        }
    }
    Ok(BuildArgs {
        path: path.ok_or("`build` needs a path")?,
        out,
        stdlib,
        opt,
    })
}

/// Resolve the stdlib root for a directory run: an explicit `--stdlib` override
/// wins, else `$CK_STDLIB`, else the repo `tests/corpus/stdlib` located
/// beside the `ckc` executable (the bootstrap default — real stdlib packaging
/// is later).
pub(crate) fn resolve_stdlib(override_path: Option<PathBuf>) -> Result<PathBuf, String> {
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

/// Walk up from the `ckc` executable to the repo's `tests/corpus/stdlib` —
/// the live, freestanding CkLang stdlib, THE default since FS8 (`stdlib_old`,
/// the libc link mode's stdlib, was deleted with the `ck_rt` crate). `ckc`
/// lives at `<repo>/src/rust/target/.../ckc`. Returns `None` outside a repo
/// checkout, where the caller must be explicit.
fn default_stdlib() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.ancestors()
        .map(|dir| dir.join("tests").join("corpus").join("stdlib"))
        .find(|candidate| candidate.is_dir())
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
pub(crate) fn process_exit_code(code: i32) -> ExitCode {
    #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
    // Reason: an exit status is the low 8 bits of the program's code by OS
    // convention; the mask makes the narrowing explicit and lossless of intent.
    ExitCode::from((code & 0xff) as u8)
}

/// Run the single-file front-end over `path`. Without `traps`, render any
/// diagnostics (clean → reports clean, exit 0; otherwise exit non-zero). With
/// `traps`, print the file's diagnostics as one `trap.md` block. A non-diagnostic
/// load failure (unreadable file, no module declaration) exits non-zero.
fn check_file(path: &Path, traps: bool) -> ExitCode {
    match app::load_diagnostics(path) {
        Err(message) => {
            eprint!("{message}");
            ExitCode::FAILURE
        }
        Ok((src, diagnostics)) => {
            if traps {
                print!(
                    "{}",
                    check::trap_block(
                        &check::file_label(path),
                        &ck_cktest::diagnostics_to_traps(&diagnostics, &src)
                    )
                );
            } else if diagnostics.is_empty() {
                println!("ckc: {} is clean", path.display());
            } else {
                let path_str = load::display_path(path);
                eprint!(
                    "{}",
                    ck_diag::render_file(&diagnostics, &path_str, &src, load::stderr_style())
                );
            }
            if diagnostics.is_empty() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
    }
}

/// Run the project-closure front-end over the app rooted at `dir` (app + injected
/// `stdlib`), attributing each diagnostic to its own file. Without `traps`, render
/// them per file; with `traps`, print one `trap.md` block per file that emitted
/// any. A clean app reports clean and exits 0; otherwise exits non-zero. Reuses
/// [`app::closure_diagnostics`] — the same `closure_load` the `run` path and the
/// corpus reconcile gate consume.
///
/// Before rendering, guards against the vacuous-green failure mode (debt #58):
/// `dir` is already canonicalized by [`check_cmd`], but the closure could still
/// attribute zero app-owned files (a genuinely empty directory, or a future
/// regression re-opening the `starts_with(app_root)` mismatch) — that is a hard
/// error, never a silent "is clean" over nothing.
fn check_project(dir: &Path, stdlib: &Path, traps: bool) -> ExitCode {
    // The rendering itself lives in `crate::check`, as a function of its inputs,
    // so the resident `ckc serve` transaction answers with the SAME bytes rather
    // than a second implementation of them. This process supplies the two inputs
    // a served transaction takes from the client instead: its own stderr style
    // and its own cwd.
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"));
    let bold = matches!(load::stderr_style(), ck_diag::Style::Bold);
    let text = check::project_text(dir, stdlib, traps, bold, &cwd);
    print!("{}", text.stdout);
    eprint!("{}", text.stderr);
    if text.clean {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// The per-file traps for the closure rooted at `dir` (app + injected `stdlib`),
/// each app-owned file's diagnostics lowered to the `trap.md` `E####: line, col`
/// grammar via the same [`ck_cktest::diagnostics_to_traps`] the reconcile gate
/// reads. Files with no diagnostics are omitted. This is what `ckc check --traps`
/// prints; exposed so a test can assert the command emits the same, well-formed
/// grammar the gate consumes — one converter, no divergence.
#[must_use]
pub fn project_traps(dir: &Path, stdlib: &Path) -> Vec<(String, Vec<ck_cktest::TrapLine>)> {
    app::closure_diagnostics(dir, stdlib)
        .into_iter()
        .filter(|(_, _, diags)| !diags.is_empty())
        .map(|(path, src, diags)| {
            (
                check::file_label(&path),
                ck_cktest::diagnostics_to_traps(&diags, &src),
            )
        })
        .collect()
}
