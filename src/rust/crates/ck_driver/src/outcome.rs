//! `ckc outcome` — the compiler stating how far it got with an app.
//!
//! Split out of `lib.rs` (R3, the 862-line file cap): the verb is the matrix's
//! only instrument, and it carries its own args struct, its own parser, and the
//! three observers that classify where a compile stopped. It reaches back into
//! the root only for what every verb shares — [`crate::USAGE`],
//! [`crate::resolve_stdlib`], [`crate::resolve_arg_path`].

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::{USAGE, app, compile, harness, link, meta, resolve_arg_path, resolve_stdlib};

/// The positional path, `--entry <test>`, an optional `--stdlib <path>`, and
/// `--opt <level>`, parsed from `outcome`'s arguments (order-independent).
#[derive(Debug)]
struct OutcomeArgs {
    /// Every app to observe, in argument order — see the batch note on
    /// [`outcome_cmd`] for why this is a list.
    paths: Vec<PathBuf>,
    /// Which command is asked of the app. `run` is the default and is not
    /// writable, exactly as in a `# capability` block: one spelling per fact.
    entry: ck_cktest::Entry,
    stdlib: Option<PathBuf>,
    opt: ck_codegen::BackendOpt,
}

/// `ckc outcome <dir>... [--entry test]` — print, one row per app, HOW FAR the
/// compiler got with it and what it produced there.
///
/// The compiler stating its own outcome, in the `# capability` vocabulary:
///
/// ```text
/// typecheck: E0706, E0708      the front end refused it, with this code multiset
/// lower: WithMutTarget         F1 refused it, naming the `LowerError` variant
/// codegen: Unsupported         F2 refused it, naming the `CodegenError` variant
/// init: 101                    `config`'s `init` ran at build time and exited nonzero
/// runs: 42                     it compiled, linked and exited with this code
/// tests: 2 passed, 1 failed    `ckc test` ran its `test fn`s to this tally
/// ```
///
/// # Why this is a compiler verb and not a test harness
///
/// `tests/capability/` pins 441 cells to these five forms, and until now the
/// only instrument that could read them was a Rust integration test matching on
/// `ck_lower::LowerError` and `ck_codegen::CodegenError` **in process**. That
/// makes the matrix un-runnable against any other implementation of CkLang —
/// including `ckc.ck`, which Law 5 says replaces this compiler. An oracle that
/// can only judge the compiler it is linked into cannot make that trip.
///
/// The rendering is [`ck_cktest::CapabilityCell`]'s own `Display`, the same type
/// the fixture parser produces, so the printed line and the declared block can
/// never drift into two spellings of one fact. One row per app:
///
/// ```text
/// <app dir name>\t<block line>[\t<block line>]
/// <app dir name>\tERROR\t<why no outcome could be stated>
/// ```
///
/// The block is at most two lines (an `entry: test` above a non-`tests:`
/// outcome), so tab-joining is lossless and the caller splits it back.
///
/// # Why it takes MANY apps
///
/// The stdlib artifact — 64 files parsed, resolved and type-checked — is
/// memoized per PROCESS ([`matcher_eval::build_matcher_and_claims`]). One app
/// per process therefore pays that build every time: over
/// `tests/capability/`'s 475 cells that is 475 cold stdlib builds to observe
/// 475 tiny programs, and it dominates everything else by an order of
/// magnitude. Handing a whole batch to one process is what the in-process Rust
/// harness got for free, and it is the only reason this verb takes a list
/// rather than a path.
///
/// **A stage with no form is an error, not a guess.** Monomorphisation refuses
/// some cells (`impl_method_signature_size_param`), and the matrix has no verb
/// for it. Printing the nearest form would bless a wrong reading into the
/// baseline, so the verb exits non-zero and says which stage it was.
///
/// # It runs on the HOST, deliberately
///
/// `run` executes in the Alpine container because a user's program is a user's
/// program. These are 441 cells this repo owns, each a few lines, and the
/// binary is the same `-nostdlib -static -no-pie` ELF either way (`link.rs`:
/// "the same binary runs host-side"). The floor opens `meta.stream` at
/// `AT_FDCWD`, so the tally is read from the run's own scratch dir exactly as
/// it is read through the mount. What the container buys here is 441 round
/// trips.
pub(crate) fn outcome_cmd(args: &[String]) -> ExitCode {
    let parsed = match parse_outcome_args(args) {
        Ok(parsed) => parsed,
        Err(message) => {
            eprintln!("ckc: {message}\n\n{USAGE}");
            return ExitCode::FAILURE;
        }
    };
    let stdlib = match resolve_stdlib(parsed.stdlib).and_then(|s| resolve_arg_path(&s)) {
        Ok(stdlib) => stdlib,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
    };

    // One row per app, whatever happens to any of them: a batch that abandoned
    // its remaining apps at the first unanswerable one would report silence for
    // work it never did, and silence is indistinguishable from agreement.
    let mut failed = false;
    for path in &parsed.paths {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("?")
            .to_owned();
        match observe_outcome(path, &stdlib, parsed.entry, parsed.opt) {
            Ok(cell) => println!("{name}\t{}", cell.to_string().replace('\n', "\t")),
            Err(message) => {
                println!("{name}\tERROR\t{}", message.replace('\n', " "));
                failed = true;
            }
        }
    }

    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

/// Observe ONE app: compile it through the entry the caller selected, and
/// classify where it stopped.
fn observe_outcome(
    path: &Path,
    stdlib: &Path,
    entry: ck_cktest::Entry,
    opt: ck_codegen::BackendOpt,
) -> Result<ck_cktest::CapabilityCell, String> {
    let path = resolve_arg_path(path)?;
    let test_entry = entry == ck_cktest::Entry::Test;
    // The run entry asks what `ckc run` does, and `run` settles `init` first
    // (`crate::init`); a failed `init` is where the build stopped.
    if !test_entry {
        match crate::init::settle(&path, stdlib, opt) {
            Ok(_) => {}
            Err(crate::init::InitError::Failed { code, .. }) => {
                return Ok(ck_cktest::CapabilityCell::new(
                    entry,
                    ck_cktest::Capability::Init(code),
                ));
            }
            Err(crate::init::InitError::Compile(error)) => {
                let outcome = classify_compile_failure(error, &path, stdlib)?;
                return Ok(ck_cktest::CapabilityCell::new(entry, outcome));
            }
            Err(error) => return Err(error.to_string()),
        }
    }
    let object = if test_entry {
        compile::compile_tests_object(&path, stdlib, opt)
    } else {
        compile::compile_project_object(&path, stdlib, opt)
    };
    let outcome = match object {
        Ok(object) => observe_run(&object, &path, test_entry)?,
        Err(error) => classify_compile_failure(error, &path, stdlib)?,
    };
    Ok(ck_cktest::CapabilityCell::new(entry, outcome))
}

/// Which stage a compile failure stopped at, in the matrix's vocabulary.
///
/// Matched on the error **variant**, never on a slice of its rendered message,
/// so rewording a diagnostic cannot move a cell.
fn classify_compile_failure(
    error: compile::CompileError,
    app: &Path,
    stdlib: &Path,
) -> Result<ck_cktest::Capability, String> {
    match error {
        compile::CompileError::FrontEnd(rendered) => {
            // The identity of a front-end refusal is its code multiset, which
            // the rendered text does not carry structurally — so the check
            // cascade is asked again for the codes themselves.
            let (_, files) = app::closure_check_diagnostics(app, stdlib);
            let codes: Vec<String> = files
                .iter()
                .flat_map(|(_, _, diags)| diags.iter().map(|d| String::from(d.code)))
                .collect();
            if codes.is_empty() {
                return Err(format!(
                    "the front end rejected the app, but the check pass reported no \
                     diagnostic to name it by. Rendered failure:\n{rendered}"
                ));
            }
            Ok(ck_cktest::Capability::typecheck(codes))
        }
        compile::CompileError::Lowering(e) => Ok(ck_cktest::Capability::Lower(e.kind().to_owned())),
        // LC6 stamping is a DRIVER stage between F1 and F2, so it gets its own
        // outcome form rather than being folded into `codegen:` — matched on
        // `MonoError::kind`, never on the rendered message, like its siblings.
        compile::CompileError::Monomorphize(e) => {
            Ok(ck_cktest::Capability::Monomorphize(e.kind().to_owned()))
        }
        compile::CompileError::Codegen(e) => Ok(ck_cktest::Capability::Codegen(
            match e {
                ck_codegen::CodegenError::Unsupported(_) => "Unsupported",
                ck_codegen::CodegenError::Backend(_) => "Backend",
            }
            .to_owned(),
        )),
        other => Err(format!(
            "the app stopped at a stage the capability matrix has no outcome form for — \
             it is neither a front-end, lowering, monomorphization, codegen, nor run \
             result. Give it its own form rather than forcing it into an existing \
             one:\n{other}"
        )),
    }
}

/// Link the object and run it here, on the host, in a scratch dir of its own.
///
/// The `tests:` tally comes from [`harness::reconcile`] over the meta stream the
/// floor wrote beside the binary — the same function the CLI prints — so a cell
/// pins what the TESTS did, not how the runner then worded its summary.
fn observe_run(
    object: &[u8],
    app: &Path,
    test_entry: bool,
) -> Result<ck_cktest::Capability, String> {
    let crt = link::find_crt().ok_or(
        "the freestanding crt `ck_start.o` was not found next to `ckc` — rebuild `ck_driver`",
    )?;
    let name = app
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("program")
        .to_owned();
    let scratch = std::env::temp_dir().join(format!("ck-outcome-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    std::fs::create_dir_all(&scratch).map_err(|e| format!("create the scratch dir: {e}"))?;
    let binary = link::link_executable_freestanding_at(object, &crt, &scratch, &name)
        .map_err(|e| format!("{e}"))?;

    // cwd is the scratch dir: the floor opens `meta.stream` at `AT_FDCWD`, so
    // the stream lands beside the binary exactly as it lands in `/work/<key>/`.
    let status = std::process::Command::new(&binary)
        .current_dir(&scratch)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map_err(|e| format!("could not run the linked binary: {e}"))?;

    // The two entries read DIFFERENT things off the same finished process.
    //
    // `tests:` pins the reconciled tally and nothing else — "a cell must pin
    // what the TESTS did", and the exit status of a test runner also carries
    // the runner's own trustworthiness gate. So the stream is read whatever
    // became of the process: a suite that dies after reporting a failed test
    // still reported it — `a_false_test_predicate_fails_the_suite` exits 1 (the
    // failure count IS the exit code) and its tally is read all the same.
    //
    // `runs:` pins the process's exit code. A signal death is a value here —
    // 128 + n, the encoding `docker exec`'s shell hands back on the container
    // path, so five trap cells (`runs: 132`, `runs: 151`) keep their declared
    // numbers when the same binary is run here instead.
    //
    // This is deliberately NOT the stance `tests/common/mod.rs`'s `exit_code`
    // takes: there the process that died was `ckc` itself on a machine with a
    // degrading core, and folding a crashed compiler into a number would bless
    // a miscompile into a baseline. Here the process is the cell's own program,
    // and its trap is the thing being pinned.
    let outcome = if test_entry {
        // A finished process has finished writing: one poll is the whole
        // stream, with none of the container path's settle window.
        let events = meta::StreamReader::new(&scratch.join(meta::META_STREAM_FILE)).poll();
        let report = harness::reconcile(&events);
        ck_cktest::Capability::Tests {
            passed: report.passed_count(),
            failed: report.failed_count(),
        }
    } else {
        use std::os::unix::process::ExitStatusExt as _;
        ck_cktest::Capability::Runs(
            status
                .code()
                .unwrap_or_else(|| 128 + status.signal().unwrap_or(0)),
        )
    };
    let _ = std::fs::remove_dir_all(&scratch);
    Ok(outcome)
}

/// Parse `outcome`'s arguments: one or more positional paths, `--entry <test>`,
/// an optional `--stdlib <path>`, and `--opt <none|speed>`. The flags apply to
/// every path in the invocation, so a caller with two entries makes two calls.
fn parse_outcome_args(args: &[String]) -> Result<OutcomeArgs, String> {
    let mut paths: Vec<PathBuf> = Vec::new();
    let mut stdlib: Option<PathBuf> = None;
    let mut entry = ck_cktest::Entry::Run;
    let mut opt = ck_codegen::BackendOpt::default();
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--entry" => {
                let value = iter.next().ok_or("`--entry` needs a value (`test`)")?;
                // `run` is the implicit default and is deliberately NOT
                // writable — the same rule the `# capability` block enforces.
                if value != "test" {
                    return Err(format!(
                        "`--entry` admits only `test` (`run` is the unwritable default), got `{value}`"
                    ));
                }
                entry = ck_cktest::Entry::Test;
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
            positional => paths.push(PathBuf::from(positional)),
        }
    }
    if paths.is_empty() {
        return Err("`outcome` needs at least one path".to_owned());
    }
    Ok(OutcomeArgs {
        paths,
        entry,
        stdlib,
        opt,
    })
}
