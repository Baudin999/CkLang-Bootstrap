//! `ckc disassemble <path> [query]` — assembly visibility as a first-class
//! compiler verb (godbolt-style, for the freestanding ELF).
//!
//! Every perf diagnosis in this project's history was a hand-run `objdump` over
//! the emitted static ELF (`primes_actor_garage_wheel_v3_call_ceiling`,
//! `freestanding_actor_run`, …). This verb makes that a `ckc` verb: it drives
//! the **same** compile + link path `ckc run` uses (minus the container `exec`),
//! then disassembles the emitted binary with host `objdump` and prints it —
//! optionally filtered to the function(s) whose symbol matches `<query>`.
//!
//! It REVEALS what was emitted; it changes nothing. The compiler stays dumb: no
//! new compilation mode, no symbol side-table, no name→symbol map (the emitted
//! function symbols are `FnId`-keyed — `ck_entry`, `ck_user_fn_<id>`,
//! `ck_test_behavior_<n>` — so the header names the **emitted symbol**, the
//! compiler's own name for the function; a source module/file is not cheaply
//! reachable from the linked ELF and is not fabricated here).
//!
//! `objdump` is shelled out exactly as the freestanding gates already do; a
//! missing `objdump` is a graceful, actionable error, not a panic.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::sync::atomic::{AtomicU32, Ordering};

use ck_codegen::BackendOpt;

use crate::{compile, link};

/// A failure somewhere along the compile → link → disassemble chain. Each maps
/// to a single actionable stderr line (the `run` path's `RunError` shape).
enum DisassembleError {
    /// The path could not be canonicalized (most often: it does not exist).
    PathResolve {
        path: PathBuf,
        source: std::io::Error,
    },
    /// The app failed to compile (front-end / type-check / codegen).
    Compile(compile::CompileError),
    /// The freestanding crt (`ck_start.o`) was not found beside `ckc`.
    NoCrt,
    /// No stdlib root could be resolved for a directory disassembly.
    NoStdlib,
    /// Linking the object into a freestanding ELF failed.
    Link(link::LinkError),
    /// The scratch link directory could not be created.
    Io(std::io::Error),
    /// `objdump` could not be spawned (host binutils absent / not on `PATH`).
    ObjdumpNotFound(std::io::Error),
    /// `objdump` ran but exited non-zero; carries its captured stderr.
    ObjdumpFailed(String),
}

impl std::fmt::Display for DisassembleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::PathResolve { path, source } => {
                write!(f, "ckc: could not resolve `{}`: {source}", path.display())
            }
            Self::Compile(e) => write!(f, "{e}"),
            Self::NoCrt => write!(
                f,
                "ckc: the freestanding crt `ck_start.o` was not found next to `ckc` — rebuild `ck_driver`"
            ),
            Self::NoStdlib => write!(
                f,
                "ckc: could not locate the bootstrap stdlib; pass `--stdlib <path>` or set `CK_STDLIB`"
            ),
            Self::Link(e) => write!(f, "ckc: {e}"),
            Self::Io(e) => write!(f, "ckc: could not create the scratch link directory: {e}"),
            Self::ObjdumpNotFound(e) => write!(
                f,
                "ckc: could not run `objdump`: {e}\n      install host binutils (the `objdump` disassembler) to use `ckc disassemble`"
            ),
            Self::ObjdumpFailed(stderr) => write!(f, "ckc: `objdump -d` failed:\n{stderr}"),
        }
    }
}

/// The positional path, an optional positional `query`, an optional `--stdlib`
/// override, and the `--opt` backend level — parsed order-independently (the two
/// positionals excepted: the first is the path, the second the query).
#[derive(Debug)]
struct DisassembleArgs {
    path: PathBuf,
    query: Option<String>,
    stdlib: Option<PathBuf>,
    opt: BackendOpt,
}

/// Parse `disassemble`'s arguments: `<path> [query]`, with the same `--stdlib
/// <path>` and `--opt <none|speed>` flags `run` accepts. A missing path, a
/// third positional, or an unknown flag is an error.
fn parse_args(args: &[String]) -> Result<DisassembleArgs, String> {
    let mut path: Option<PathBuf> = None;
    let mut query: Option<String> = None;
    let mut stdlib: Option<PathBuf> = None;
    let mut opt = BackendOpt::default();
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--stdlib" => {
                let value = iter.next().ok_or("`--stdlib` needs a path")?;
                stdlib = Some(PathBuf::from(value));
            }
            "--opt" => {
                let value = iter
                    .next()
                    .ok_or("`--opt` needs a level (`none` or `speed`)")?;
                opt = BackendOpt::from_flag(value)
                    .ok_or_else(|| format!("`--opt` expects `none` or `speed`, got `{value}`"))?;
            }
            flag if flag.starts_with("--") => return Err(format!("unknown flag `{flag}`")),
            positional if path.is_none() => path = Some(PathBuf::from(positional)),
            positional if query.is_none() => query = Some(positional.to_owned()),
            extra => return Err(format!("unexpected argument `{extra}`")),
        }
    }
    Ok(DisassembleArgs {
        path: path.ok_or("`disassemble` needs a path")?,
        query,
        stdlib,
        opt,
    })
}

/// `ckc disassemble <path> [query]` — compile + link the app freestanding (no
/// container run), then print the emitted ELF's disassembly. With a `query`,
/// print only the function(s) whose symbol contains it (case-insensitive
/// substring); a query that matches nothing lists the available function symbols
/// and exits non-zero.
///
/// `resolve_stdlib` mirrors `run`/`test`: an explicit `--stdlib` wins, else
/// `$CK_STDLIB`, else the repo default beside `ckc`.
pub(crate) fn disassemble_cmd(args: &[String], usage: &str) -> ExitCode {
    let parsed = match parse_args(args) {
        Ok(parsed) => parsed,
        Err(message) => {
            eprintln!("ckc: {message}\n\n{usage}");
            return ExitCode::FAILURE;
        }
    };
    match run(&parsed) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

/// Compile + link + disassemble, returning the process exit code (a no-match
/// query is `FAILURE`, an empty-but-successful disassembly is `SUCCESS`).
fn run(parsed: &DisassembleArgs) -> Result<ExitCode, DisassembleError> {
    let object = compile_object(parsed)?;
    let crt = link::find_crt().ok_or(DisassembleError::NoCrt)?;
    let name = binary_name_for(&parsed.path);
    let scratch = unique_scratch_dir(&name);
    std::fs::create_dir_all(&scratch).map_err(DisassembleError::Io)?;
    let guard = Teardown::new(scratch.clone());
    let binary = link::link_executable_freestanding_at(&object, &crt, &scratch, &name)
        .map_err(DisassembleError::Link)?;
    let disasm = objdump(&binary)?;
    let blocks = parse_blocks(&disasm);
    let code = emit(&blocks, parsed.query.as_deref(), &name);
    drop(guard);
    Ok(code)
}

/// Compile the app to object bytes through the SAME entry the `run` path uses: a
/// directory is a project closure (needs the stdlib root), a `.ck` file compiles
/// its `main`. The path is canonicalized first (the loader's app-file
/// attribution is `starts_with(app_root)` — see `run::run_project`).
fn compile_object(parsed: &DisassembleArgs) -> Result<Vec<u8>, DisassembleError> {
    let path = canonicalize(&parsed.path)?;
    if path.is_dir() {
        let stdlib = canonicalize(&resolve_stdlib(parsed.stdlib.clone())?)?;
        compile::compile_project_object(&path, &stdlib, parsed.opt)
            .map_err(DisassembleError::Compile)
    } else {
        compile::compile_main_object(&path, parsed.opt).map_err(DisassembleError::Compile)
    }
}

/// Resolve the stdlib root for a directory disassembly — the same cascade
/// `run`/`test` apply: explicit `--stdlib`, else `$CK_STDLIB`, else the repo
/// `tests/corpus/stdlib` beside the `ckc` executable.
fn resolve_stdlib(override_path: Option<PathBuf>) -> Result<PathBuf, DisassembleError> {
    if let Some(path) = override_path {
        return Ok(path);
    }
    if let Ok(env) = std::env::var("CK_STDLIB") {
        return Ok(PathBuf::from(env));
    }
    let exe = std::env::current_exe().map_err(|_| DisassembleError::NoStdlib)?;
    exe.ancestors()
        .map(|dir| dir.join("tests").join("corpus").join("stdlib"))
        .find(|candidate| candidate.is_dir())
        .ok_or(DisassembleError::NoStdlib)
}

/// A single disassembled function: its `objdump` symbol name, load address, and
/// the raw instruction lines of its block (verbatim from `objdump`).
struct FnBlock {
    symbol: String,
    address: String,
    lines: Vec<String>,
}

/// Parse `objdump -d` output into per-function blocks, keyed on the
/// `<addr> <symbol>:` header lines `objdump` emits (the symbol-range extraction
/// the freestanding gates do by hand). Preamble (`file format …`, `Disassembly
/// of section …`) and blank separators are dropped — only the function bodies
/// are kept.
fn parse_blocks(disasm: &str) -> Vec<FnBlock> {
    let mut blocks: Vec<FnBlock> = Vec::new();
    for line in disasm.lines() {
        if let Some((address, symbol)) = parse_header(line) {
            blocks.push(FnBlock {
                symbol,
                address,
                lines: Vec::new(),
            });
        } else if let Some(block) = blocks.last_mut() {
            // Keep instruction lines; drop the blank separators between blocks.
            if !line.trim().is_empty() {
                block.lines.push(line.to_owned());
            }
        }
    }
    blocks
}

/// Recognize an `objdump` function header — `0000000000401000 <ck_entry>:` —
/// returning `(address, symbol)`. A line is a header iff it ends with `>:` and
/// carries a ` <` opener; every other line (instructions, section banners) is
/// not.
fn parse_header(line: &str) -> Option<(String, String)> {
    let rest = line.strip_suffix(">:")?;
    let (address, symbol) = rest.split_once(" <")?;
    let address = address.trim();
    if address.is_empty() || address.contains(char::is_whitespace) {
        return None;
    }
    Some((address.to_owned(), symbol.to_owned()))
}

/// Print the disassembly. With no `query`, every function block is printed; with
/// a `query`, only the blocks whose symbol contains it (case-insensitive
/// substring) — and a query that matches nothing prints the available symbols to
/// stderr and returns `FAILURE`. An empty binary (no blocks at all) is reported,
/// never silently blank.
fn emit(blocks: &[FnBlock], query: Option<&str>, app: &str) -> ExitCode {
    if blocks.is_empty() {
        eprintln!("ckc: the emitted binary disassembled to no function symbols");
        return ExitCode::FAILURE;
    }
    let selected: Vec<&FnBlock> = match query {
        None => blocks.iter().collect(),
        Some(q) => {
            let needle = q.to_lowercase();
            blocks
                .iter()
                .filter(|b| b.symbol.to_lowercase().contains(&needle))
                .collect()
        }
    };
    if selected.is_empty() {
        let query = query.unwrap_or("");
        eprintln!("ckc: no function symbol matches `{query}` in `{app}`.");
        eprintln!("available function symbols:");
        for block in blocks {
            eprintln!("  {}", block.symbol);
        }
        return ExitCode::FAILURE;
    }
    print_note(app, query, selected.len(), blocks.len());
    for block in selected {
        print_block(block);
    }
    ExitCode::SUCCESS
}

/// A one-time banner: which app was disassembled, how many of its function
/// symbols are shown, and the honest caveat that the header names the EMITTED
/// symbol (`FnId`-keyed) — the source module/file is not recoverable from the
/// linked ELF.
fn print_note(app: &str, query: Option<&str>, shown: usize, total: usize) {
    match query {
        Some(q) => println!(
            ";; ckc disassemble `{app}` — {shown} of {total} function symbol(s) matching `{q}`"
        ),
        None => println!(";; ckc disassemble `{app}` — {total} function symbol(s)"),
    }
    println!(";; headers name the emitted symbol (source module not recoverable from the ELF)");
    println!();
}

/// Print one function block: a `;;`-prefixed header naming the emitted symbol
/// and its load address, then the block's instruction lines verbatim.
fn print_block(block: &FnBlock) {
    println!(";; ── fn `{}`  @ 0x{}", block.symbol, block.address);
    for line in &block.lines {
        println!("{line}");
    }
    println!();
}

/// Disassemble `binary` with host `objdump -d`. A missing `objdump` is a
/// graceful, actionable error (not a panic); a non-zero exit carries its stderr.
fn objdump(binary: &Path) -> Result<String, DisassembleError> {
    let out = Command::new("objdump")
        .arg("-d")
        .arg(binary)
        .output()
        .map_err(DisassembleError::ObjdumpNotFound)?;
    if !out.status.success() {
        return Err(DisassembleError::ObjdumpFailed(
            String::from_utf8_lossy(&out.stderr).into_owned(),
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Canonicalize `path`, mapping the failure to [`DisassembleError::PathResolve`]
/// with the offending path attached (the `run` path's guard).
fn canonicalize(path: &Path) -> Result<PathBuf, DisassembleError> {
    std::fs::canonicalize(path).map_err(|source| DisassembleError::PathResolve {
        path: path.to_path_buf(),
        source,
    })
}

/// The binary name for a source path: its file stem (`Main.ck` → `Main`, a
/// directory → its own name), falling back to `program`.
fn binary_name_for(path: &Path) -> String {
    path.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("program")
        .to_owned()
}

/// A process-unique scratch directory under the host temp root. This verb never
/// runs a container, so it never touches the shared `ck-work` bind-mount root —
/// it links into its own namespace, cleaned on drop (mirrors the call-ceiling
/// gate's scratch idiom).
fn unique_scratch_dir(prefix: &str) -> PathBuf {
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "ck-disassemble-{prefix}-{}-{seq}",
        std::process::id()
    ))
}

/// Removes this run's scratch link dir on drop (the object, the linked ELF).
struct Teardown {
    dir: PathBuf,
}

impl Teardown {
    fn new(dir: PathBuf) -> Self {
        Self { dir }
    }
}

impl Drop for Teardown {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(parts: &[&str]) -> Vec<String> {
        parts.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn parses_bare_path() {
        let parsed = parse_args(&argv(&["app"])).expect("bare path parses");
        assert_eq!(parsed.path, PathBuf::from("app"));
        assert!(parsed.query.is_none());
    }

    #[test]
    fn parses_path_and_query() {
        let parsed = parse_args(&argv(&["app", "ck_entry"])).expect("path + query parses");
        assert_eq!(parsed.query.as_deref(), Some("ck_entry"));
    }

    #[test]
    fn parses_stdlib_and_query_order_independent() {
        let parsed = parse_args(&argv(&["--stdlib", "std", "app", "greet"]))
            .expect("flag before positionals parses");
        assert_eq!(parsed.stdlib, Some(PathBuf::from("std")));
        assert_eq!(parsed.path, PathBuf::from("app"));
        assert_eq!(parsed.query.as_deref(), Some("greet"));
    }

    #[test]
    fn rejects_third_positional() {
        let err = parse_args(&argv(&["app", "query", "extra"])).expect_err("third positional");
        assert!(err.contains("extra"), "message echoes the extra arg: {err}");
    }

    #[test]
    fn requires_a_path() {
        let err = parse_args(&argv(&[])).expect_err("no path");
        assert!(
            err.contains("path"),
            "message names the missing path: {err}"
        );
    }

    #[test]
    fn parses_a_header_line() {
        let parsed = parse_header("0000000000401000 <ck_entry>:").expect("header parses");
        assert_eq!(
            parsed,
            ("0000000000401000".to_owned(), "ck_entry".to_owned())
        );
    }

    #[test]
    fn rejects_a_non_header_line() {
        assert!(parse_header("  401004:\t55\tpush   %rbp").is_none());
        assert!(parse_header("Disassembly of section .text:").is_none());
    }

    #[test]
    fn splits_into_blocks_and_drops_preamble() {
        let disasm = "\
program:     file format elf64-x86-64

Disassembly of section .text:

0000000000401000 <ck_entry>:
  401000:\tf3 0f 1e fa\tendbr64
  401004:\t55\tpush   %rbp

0000000000401100 <ck_user_fn_0>:
  401100:\tc3\tret
";
        let blocks = parse_blocks(disasm);
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0].symbol, "ck_entry");
        assert_eq!(blocks[0].lines.len(), 2);
        assert_eq!(blocks[1].symbol, "ck_user_fn_0");
        assert_eq!(blocks[1].lines.len(), 1);
    }
}
