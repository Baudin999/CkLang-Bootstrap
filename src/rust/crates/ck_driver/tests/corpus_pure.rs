//! The **pure corpus** oracle: every program in `tests/corpus_pure/` is
//! compiled by BOTH compilers — the Rust bootstrap `ckc` and the self-hosted
//! `ckc.ck` (`src/cklang/compiler`, itself compiled and run by the bootstrap
//! in the shared `ck-test` container) — and the two verdicts must equal the
//! program's pinned exit code. Law 5's ratchet: the day the whole oracle is
//! green under `ckc.ck` alone, the Rust dies.
//!
//! Each corpus program is one `Main.ck`-shaped file, and its FIRST line says
//! which of the two kinds of program it is:
//!
//!   · `// exit: N` — a PURE row. The program reads nothing, so it has one
//!     exit and the pin IS that exit, a value the compiler computes.
//!   · `// io: [b1 b2 ...] -> N` — an INPUT row. The program reads stdin, so
//!     it has no single exit: it is a FUNCTION of its input, and one line
//!     pins one point of that function. Every LEADING `// io:` line is one
//!     more case — the bracketed decimal bytes are fed on fd 0, `N` is the
//!     exit they must produce — and a row carries at least one.
//!
//! Programs are DISCOVERED, never listed: dropping a file into the directory
//! is the whole wiring, in either form. Only an exclusion is written by hand
//! — each [`EXCLUDED`] entry carries the one reason it may not run yet, and
//! an entry is an unpaid bill (CLAUDE.md §3a), never a settled state.
//!
//! The bootstrap runs each program as an ordinary project; the self-hosted
//! compiler reads it as `input.ck` in its container work dir and emits
//! `a.out`, a freestanding ELF64 this harness then executes directly on the
//! host. Three numbers — pin, bootstrap exit, emitted-program exit — are
//! asserted equal, never approximated. An input row asserts those same three
//! numbers ONCE PER CASE, with the case's bytes piped to both runs: the
//! bootstrap's container run takes `--interactive`, which is what makes
//! `docker exec` hand the piped bytes to the program's fd 0; the emitted ELF
//! is spawned on the host with the same bytes on a pipe. The contract
//! EXTENDS — a row with input is held to more, never to less.
//!
//! Programs sharing one pin are spellings of ONE value, so their emitted
//! images must additionally be byte-identical (Laws 1 and 4) — the groups,
//! too, are discovered from the pins. An input row's image obeys the other
//! half of that law: compiled twice it is the same bytes, because the image
//! is a function of the SOURCE alone (Law 1 — every size and offset is a
//! number the compiler computes from source, and no byte of input can move
//! one).
//!
//! One global lock serializes every container drive (CLAUDE.md §5: the
//! machine is finite — one build/test at a time, never parallel suites).

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard};

mod common;
use common::{ck_binary, exit_code};

/// Programs the oracle may NOT drive yet, each with the ONE reason it is
/// excluded. The goal state is the empty list; a stale entry — naming a file
/// that no longer exists — or an entry without a reason fails the run.
const EXCLUDED: [(&str, &str); 0] = [];

/// Every `.ck` program in `tests/corpus_pure/`, sorted, minus [`EXCLUDED`].
fn corpus_programs() -> Vec<String> {
    let dir = repo_root().join("tests").join("corpus_pure");
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .expect("tests/corpus_pure exists")
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| {
            std::path::Path::new(n)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("ck"))
        })
        .collect();
    names.sort();
    assert!(
        !names.is_empty(),
        "tests/corpus_pure holds no programs — the oracle has nothing to prove"
    );
    for (excluded, reason) in EXCLUDED {
        assert!(
            names.iter().any(|n| n.as_str() == excluded),
            "EXCLUDED names `{excluded}`, which is not in tests/corpus_pure — \
             a stale exclusion is debt without a bill"
        );
        assert!(
            !reason.trim().is_empty(),
            "EXCLUDED entry `{excluded}` carries no reason — an unjustified \
             exclusion is an invisible warning"
        );
    }
    names.retain(|n| !EXCLUDED.iter().any(|(e, _)| *e == n.as_str()));
    names
}

/// The oracle over the whole corpus: every discovered program through both
/// compilers, every disagreement reported — never just the first.
#[test]
fn the_oracle_agrees_on_every_corpus_program() {
    let _serial = container_lock();
    let mut failures = Vec::new();
    for name in corpus_programs() {
        if let Err(failure) = oracle(&name) {
            failures.push(failure);
        }
    }
    assert!(
        failures.is_empty(),
        "the oracle disagrees on {} program(s):\n  - {}",
        failures.len(),
        failures.join("\n  - ")
    );
}

/// Law 4, asserted in bytes: EVERY spelling of one value emits the
/// byte-identical image. Programs sharing a pinned exit ARE spellings of one
/// value — a literal, an operator chain, a const (forward or not), a helper
/// fn with a let — so their images may not differ in a single byte, size
/// included: the value exists before the program does (Law 1), and the
/// spelling has no size.
///
/// INPUT rows take no part in this law, and the exclusion is not a
/// concession: an io row's `N` is a SAMPLE, not a value. Two input programs
/// that both exit 42 on the byte `7` are not two spellings of 42 — they are
/// two functions that happen to meet at one point, and demanding one image of
/// them would assert something neither the pin nor the Laws claim. Their own
/// determinism claim is [`an_input_program_compiles_to_the_same_image_twice`].
#[test]
fn every_spelling_of_one_value_emits_one_image() {
    let _serial = container_lock();
    let mut groups: BTreeMap<i32, Vec<String>> = BTreeMap::new();
    for name in corpus_programs() {
        let source = corpus_source(&name);
        if let Pin::Pure(exit) = pin(&source, &name) {
            groups.entry(exit).or_default().push(name);
        }
    }
    let mut failures = Vec::new();
    for (pin, names) in groups.iter().filter(|(_, names)| names.len() >= 2) {
        match selfhost_emit(&names[0]) {
            Err(failure) => failures.push(failure),
            Ok(reference) => {
                for name in &names[1..] {
                    match selfhost_emit(name) {
                        Err(failure) => failures.push(failure),
                        Ok(image) if image != reference => failures.push(format!(
                            "{name}: image differs from {}'s — every spelling of \
                             {pin} must fold to one image (Laws 1 and 4)",
                            names[0]
                        )),
                        Ok(_) => {}
                    }
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} spelling(s) broke the one-image law:\n  - {}",
        failures.len(),
        failures.join("\n  - ")
    );
}

/// Law 1 and Law 4 over an input row's IMAGE: the emitted bytes are a
/// function of the SOURCE, and of nothing else. Compiled twice, an input row
/// yields the byte-identical ELF — every size, offset and address in it is a
/// number the compiler computed before any byte of input existed, so nothing
/// in the pipeline may vary with the machine, the clock, or the run.
///
/// This is the input rows' half of [`every_spelling_of_one_value_emits_one_image`]:
/// that test groups PURE rows by the value they are spellings of, which an io
/// row has no place in (see its doc comment), so the determinism claim is made
/// here against the row's own second compile instead.
#[test]
fn an_input_program_compiles_to_the_same_image_twice() {
    let _serial = container_lock();
    let mut failures = Vec::new();
    for name in corpus_programs() {
        let source = corpus_source(&name);
        if !matches!(pin(&source, &name), Pin::Io(_)) {
            continue;
        }
        match (selfhost_emit(&name), selfhost_emit(&name)) {
            (Err(failure), _) | (_, Err(failure)) => failures.push(failure),
            (Ok(first), Ok(second)) if first != second => failures.push(format!(
                "{name}: two compiles of one source emitted DIFFERENT images \
                 ({} vs {} bytes) — the image is a function of the source alone",
                first.len(),
                second.len()
            )),
            (Ok(_), Ok(_)) => {}
        }
    }
    assert!(
        failures.is_empty(),
        "{} input row(s) broke the one-source-one-image law:\n  - {}",
        failures.len(),
        failures.join("\n  - ")
    );
}

/// One corpus program's source text.
fn corpus_source(name: &str) -> String {
    let path = repo_root().join("tests").join("corpus_pure").join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

/// The bytes `ckc.ck` emits for one corpus program — the compile half of
/// [`selfhost_verdict`], without executing the result.
fn selfhost_emit(name: &str) -> Result<Vec<u8>, String> {
    let emitted = selfhost_compile(name, &corpus_source(name))?;
    Ok(std::fs::read(&emitted.image).expect("read the emitted a.out"))
}

/// Run one corpus program through both compilers: pin == bootstrap verdict ==
/// self-host-emitted verdict, or the one sentence naming the disagreement.
/// The pin's FORM chooses which of the two oracles asks the question; both ask
/// for the same three numbers.
fn oracle(name: &str) -> Result<(), String> {
    let source = corpus_source(name);
    match pin(&source, name) {
        Pin::Pure(exit) => pure_oracle(name, &source, exit),
        Pin::Io(cases) => input_oracle(name, &source, &cases),
    }
}

/// The pure oracle: one program, one exit, three numbers.
fn pure_oracle(name: &str, source: &str, pin: i32) -> Result<(), String> {
    let bootstrap = bootstrap_verdict(name, source, None);
    if bootstrap != pin {
        return Err(format!(
            "{name}: the BOOTSTRAP compiler's program exited {bootstrap}, the pin says {pin}"
        ));
    }

    let selfhost = selfhost_verdict(name, source)?;
    if selfhost != pin {
        return Err(format!(
            "{name}: the SELF-HOSTED compiler's program exited {selfhost}, the pin says {pin}"
        ));
    }
    Ok(())
}

/// The input oracle: ONE self-hosted compile, then every pinned case driven
/// through both compilers with the case's bytes on stdin. The compile happens
/// once because the image does not depend on the input — that is the claim
/// [`an_input_program_compiles_to_the_same_image_twice`] proves separately, and
/// this test is entitled to it. Every case is reported, never just the first.
fn input_oracle(name: &str, source: &str, cases: &[IoCase]) -> Result<(), String> {
    let emitted = selfhost_compile(name, source)?;
    let mut wrong = Vec::new();
    for case in cases {
        let bootstrap = bootstrap_verdict(name, source, Some(&case.bytes));
        if bootstrap != case.exit {
            wrong.push(format!(
                "on {} the BOOTSTRAP compiler's program exited {bootstrap}, the pin says {}",
                case.spelling(),
                case.exit
            ));
        }
        let selfhost = run_emitted(name, &emitted.image, &case.bytes);
        if selfhost != case.exit {
            wrong.push(format!(
                "on {} the SELF-HOSTED compiler's program exited {selfhost}, the pin says {}",
                case.spelling(),
                case.exit
            ));
        }
    }
    if wrong.is_empty() {
        return Ok(());
    }
    Err(format!("{name}: {}", wrong.join("; ")))
}

/// One pinned case of an input row: the bytes fed on fd 0 and the exit they
/// must produce, through both compilers.
struct IoCase {
    bytes: Vec<u8>,
    exit: i32,
}

impl IoCase {
    /// The case's input, spelled the way its pin line spells it — so a failure
    /// message can be searched for verbatim in the row.
    fn spelling(&self) -> String {
        let bytes: Vec<String> = self.bytes.iter().map(u8::to_string).collect();
        format!("[{}]", bytes.join(" "))
    }
}

/// What a row's first line pins: one exit, or one case per `// io:` line.
enum Pin {
    Pure(i32),
    Io(Vec<IoCase>),
}

/// The pin on the program's first line, in whichever of the two forms that
/// line is written — strict, no fallback: a first line that is neither form
/// names the row and fails it.
fn pin(source: &str, name: &str) -> Pin {
    let first = source.lines().next().unwrap_or_default();
    if first.starts_with(IO_PREFIX) {
        Pin::Io(pinned_cases(source, name))
    } else {
        Pin::Pure(pinned_exit(source, name))
    }
}

/// The `// exit: N` pin on the program's first line — strict, no fallback.
fn pinned_exit(source: &str, name: &str) -> i32 {
    let first = source.lines().next().unwrap_or_default();
    let n = first.strip_prefix("// exit: ").unwrap_or_else(|| {
        panic!(
            "{name}: first line must be `// exit: N` or `// io: [b1 b2 ...] -> N`, got `{first}`"
        )
    });
    n.trim()
        .parse()
        .unwrap_or_else(|e| panic!("{name}: unparseable exit pin `{n}`: {e}"))
}

/// The leading run of `// io:` lines, one case each. The run ENDS at the first
/// line that is not one, so a row's cases are its opening block and an `// io:`
/// comment further down the file is source, not a pin.
fn pinned_cases(source: &str, name: &str) -> Vec<IoCase> {
    let cases: Vec<IoCase> = source
        .lines()
        .take_while(|line| line.starts_with(IO_PREFIX))
        .map(|line| io_case(line, name))
        .collect();
    assert!(
        !cases.is_empty(),
        "{name}: an io row pins at least one case — a program that reads its \
         input and is asked about no input is asked nothing"
    );
    cases
}

/// One `// io: [b1 b2 ...] -> N` line. Every way of getting it wrong names the
/// row and the line: a pin the harness half-understood would pin nothing.
fn io_case(line: &str, name: &str) -> IoCase {
    let form = "`// io: [b1 b2 ...] -> N`";
    let body = line
        .strip_prefix(IO_PREFIX)
        .unwrap_or_else(|| panic!("{name}: `{line}` is not an io pin; the form is {form}"));
    let (input, exit) = body
        .split_once("->")
        .unwrap_or_else(|| panic!("{name}: io pin `{line}` has no `->`; the form is {form}"));
    let bytes = input
        .trim()
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
        .unwrap_or_else(|| {
            panic!("{name}: io pin `{line}` does not bracket its bytes; the form is {form}")
        });
    let bytes = bytes
        .split_whitespace()
        .map(|byte| {
            byte.parse::<u8>().unwrap_or_else(|e| {
                panic!("{name}: io pin `{line}` carries `{byte}`, not a byte in 0..=255: {e}")
            })
        })
        .collect();
    let exit = exit
        .trim()
        .parse()
        .unwrap_or_else(|e| panic!("{name}: io pin `{line}` has an unparseable exit: {e}"));
    IoCase { bytes, exit }
}

/// The marker that makes a row an input row.
const IO_PREFIX: &str = "// io:";

/// Compile and run `source` with the Rust bootstrap as an ordinary project,
/// feeding `input` on stdin when the row has any; the container run's exit code
/// IS the program's.
fn bootstrap_verdict(name: &str, source: &str, input: Option<&[u8]>) -> i32 {
    let dir = temp_project(name, source);
    let work = unique_work("cp-boot");
    let _teardown = Teardown::new(&work, Some(dir.clone()));
    let status = ck_run(&work, &dir, input);
    exit_code(status, "bootstrap ckc run")
}

/// Compile `source` with the self-hosted `ckc.ck` (run by the bootstrap in
/// the container, reading `input.ck` from its work dir), then execute the
/// emitted `a.out` directly on the host.
fn selfhost_verdict(name: &str, source: &str) -> Result<i32, String> {
    let emitted = selfhost_compile(name, source)?;
    Ok(run_emitted(name, &emitted.image, &[]))
}

/// One self-hosted compile: `input.ck` in a fresh container work dir, `ckc.ck`
/// run over it, and the `a.out` it emitted left in place. The returned value
/// OWNS that directory, so a caller with several cases to drive executes the
/// one image as many times as it likes and the machine is still left clean.
struct Emitted {
    image: PathBuf,
    _teardown: Teardown,
}

fn selfhost_compile(name: &str, source: &str) -> Result<Emitted, String> {
    let work = unique_work("cp-self");
    let work_dir = work_dir(&work);
    let teardown = Teardown::new(&work, None);
    std::fs::create_dir_all(&work_dir).expect("create self-host work dir");
    std::fs::write(work_dir.join("input.ck"), source).expect("write input.ck");

    let compiler = repo_root().join("src").join("cklang").join("compiler");
    let status = ck_run(&work, &compiler, None);
    let driver = exit_code(status, "self-hosted ckc.ck run");
    if driver != 0 {
        return Err(format!(
            "{name}: ckc.ck refused (driver exit {driver} — its codes: 61 output \
             unwritable, 62 shape, 63 value range, 64 envelope, 65 input \
             unreadable, 66..=77 the value laws in Recognize's err order: u8 \
             width, zero divisor, overflow, const cycle, const envelope, paren \
             envelope, duplicate name, call depth, arity, fn/param/let \
             envelopes, 78 a carve, read length or byte index outside its \
             declared envelope)"
        ));
    }

    Ok(Emitted {
        image: work_dir.join("a.out"),
        _teardown: teardown,
    })
}

/// Execute one emitted ELF on the host with `input` on a pipe at fd 0. The
/// pipe is closed before the wait, so a program that reads to EOF sees one.
fn run_emitted(name: &str, image: &Path, input: &[u8]) -> i32 {
    let mut child = Command::new(image)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap_or_else(|e| panic!("{name}: execute {}: {e}", image.display()));
    child
        .stdin
        .take()
        .expect("the emitted program's stdin is piped")
        .write_all(input)
        .unwrap_or_else(|e| panic!("{name}: feed the emitted program's stdin: {e}"));
    let status = child
        .wait()
        .unwrap_or_else(|e| panic!("{name}: wait for {}: {e}", image.display()));
    exit_code(status, "the self-host-emitted ELF")
}

/// `ckc --container ck-test --work <work> run <dir> --stdlib <corpus stdlib>`,
/// plus `--interactive` and a pipe at fd 0 when the caller has input to feed —
/// that flag is what makes `docker exec` hand this harness's piped stdin to the
/// program inside the container.
///
/// `Some(&[])` is NOT `None`: an io row pinning `[]` asks what the program does
/// when it reads EOF immediately, so the pipe is created and closed at once. A
/// pure row passes `None` and inherits whatever stdin the test runner has,
/// which is exactly as much as a program that never reads is entitled to.
fn ck_run(work: &str, dir: &Path, input: Option<&[u8]>) -> std::process::ExitStatus {
    let stdlib = repo_root().join("tests").join("corpus").join("stdlib");
    let mut command = Command::new(ck_binary());
    command
        .args([
            "--container",
            ck_driver::container::TEST_CONTAINER,
            "--work",
            work,
        ])
        .arg("run")
        .arg(dir)
        .arg("--stdlib")
        .arg(&stdlib);
    let Some(input) = input else {
        return command.status().expect("spawn the `ckc` binary");
    };
    let mut child = command
        .arg("--interactive")
        .stdin(Stdio::piped())
        .spawn()
        .expect("spawn the `ckc` binary");
    child
        .stdin
        .take()
        .expect("the `ckc` run's stdin is piped")
        .write_all(input)
        .expect("feed the container run's stdin");
    child.wait().expect("wait for the `ckc` run to finish")
}

/// A fresh per-call temp project directory holding `project.ck` + `Main.ck`.
fn temp_project(name: &str, source: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "ck-corpus-pure-{}-{name}-{}",
        std::process::id(),
        next_seq()
    ));
    std::fs::create_dir_all(&dir).expect("create project temp dir");
    std::fs::write(
        dir.join("project.ck"),
        "mod Project\n\nconst name: String = \"corpus_pure\"\nconst deps: List<String> = []\n",
    )
    .expect("write project.ck");
    std::fs::write(dir.join("Main.ck"), source).expect("write Main.ck");
    dir
}

/// The per-run bind-mount host subdir — `ck_driver::run::work_dir_for`'s law,
/// restated locally because that fn is not in the crate's public test surface.
fn work_dir(work: &str) -> PathBuf {
    std::env::temp_dir().join("ck-work").join(work)
}

fn unique_work(prefix: &str) -> String {
    format!("{prefix}-{}-{}", std::process::id(), next_seq())
}

fn next_seq() -> u32 {
    static SEQ: AtomicU32 = AtomicU32::new(0);
    SEQ.fetch_add(1, Ordering::Relaxed)
}

/// The one-at-a-time container lock (§5). A poisoned lock (a failed sibling
/// test) still serializes — the guard itself is what matters.
fn container_lock() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The repo root, four parents above this crate's manifest dir
/// (`<repo>/src/rust/crates/ck_driver`).
fn repo_root() -> PathBuf {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut ancestors = manifest.ancestors();
    for _ in 0..4 {
        let _ = ancestors.next();
    }
    ancestors
        .next()
        .expect("repo root reachable from CARGO_MANIFEST_DIR")
        .to_path_buf()
}

/// Removes this test's work subdir (and temp project, if any) on drop — pass
/// or fail, the machine is left clean.
struct Teardown {
    work: String,
    project: Option<PathBuf>,
}

impl Teardown {
    fn new(work: &str, project: Option<PathBuf>) -> Self {
        Self {
            work: work.to_owned(),
            project,
        }
    }
}

impl Drop for Teardown {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(work_dir(&self.work));
        if let Some(dir) = &self.project {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}
