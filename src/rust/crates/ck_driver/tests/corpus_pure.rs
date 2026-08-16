//! The **pure corpus** oracle: every program in `tests/corpus_pure/` is
//! compiled by the self-hosted `ckc.ck` (`src/cklang/compiler`, itself
//! compiled and run by the bootstrap in the `ck-test` container), and the
//! program it emits must exit with the pin the row carries. Law 5's ratchet:
//! the day the whole oracle is green under `ckc.ck`, the Rust dies.
//!
//! The bootstrap is NOT a party to this oracle (owner ruling, 2026-08-16):
//! `tests/corpus_pure/` is the SELF-HOSTED compiler's oracle ONLY. There is
//! no shared test bed — the bootstrap is held to `tests/capability/` and the
//! matrix, where it lives. A second, bootstrap-produced verdict here proved
//! nothing about `ckc.ck` and charged every row a second container drive for
//! it. The pin is the truth; the self-host is the thing on trial.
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
//! The self-hosted compiler reads each program as `input.ck` in its container
//! work dir and emits `a.out`, a freestanding ELF64 this harness then executes
//! directly on the host. Two numbers — pin and emitted-program exit — are
//! asserted equal, never approximated. An input row asserts those same two
//! numbers ONCE PER CASE, the case's bytes on a pipe at the emitted program's
//! fd 0, closed before the wait so a program that reads to EOF sees one. The
//! contract EXTENDS — a row with input is held to more, never to less.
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
//!
//! This target is the enforced gate for any change touching Rust (CLAUDE.md
//! §7). A change confined to `src/cklang/` is gated by
//! `scripts/corpus-selfhost.sh` instead (owner ruling, 2026-08-16): it needs
//! no Rust rebuilt and asserts these same laws — pin agreement, one image per
//! pin-group, an input row's two-compiles-one-image — through the
//! already-built `ckc`, with ONE bootstrap compile of `ckc.ck` serving every
//! row. An [`EXCLUDED`] entry lives here, so writing one is a Rust change and
//! answers to this target.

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

/// The oracle over the whole corpus: every discovered program through the
/// self-hosted compiler, every disagreement reported — never just the first.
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

/// Run one corpus program through the self-hosted compiler: pin ==
/// self-host-emitted verdict, or the one sentence naming the disagreement.
/// The pin's FORM chooses which of the two oracles asks the question; both ask
/// the same two numbers of the same one compiler.
fn oracle(name: &str) -> Result<(), String> {
    let source = corpus_source(name);
    match pin(&source, name) {
        Pin::Pure(exit) => pure_oracle(name, &source, exit),
        Pin::Io(cases) => input_oracle(name, &source, &cases),
    }
}

/// The pure oracle: one program, one exit, two numbers.
fn pure_oracle(name: &str, source: &str, pin: i32) -> Result<(), String> {
    let selfhost = selfhost_verdict(name, source)?;
    if selfhost != pin {
        return Err(format!(
            "{name}: the SELF-HOSTED compiler's program exited {selfhost}, the pin says {pin}"
        ));
    }
    Ok(())
}

/// The input oracle: ONE self-hosted compile, then every pinned case driven
/// through the emitted image with the case's bytes on stdin. The compile
/// happens once because the image does not depend on the input — that is the
/// claim [`an_input_program_compiles_to_the_same_image_twice`] proves
/// separately, and this test is entitled to it. Every case is reported, never
/// just the first.
fn input_oracle(name: &str, source: &str, cases: &[IoCase]) -> Result<(), String> {
    let emitted = selfhost_compile(name, source)?;
    let mut wrong = Vec::new();
    for case in cases {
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
/// must produce from the self-host-emitted image.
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
    let teardown = Teardown::new(&work);
    std::fs::create_dir_all(&work_dir).expect("create self-host work dir");
    std::fs::write(work_dir.join("input.ck"), source).expect("write input.ck");

    let compiler = repo_root().join("src").join("cklang").join("compiler");
    let status = ck_run(&work, &compiler);
    let driver = exit_code(status, "self-hosted ckc.ck run");
    if driver != 0 {
        return Err(format!(
            "{name}: ckc.ck refused (driver exit {driver} — its codes, as \
             `Main.ck` tables them: 61 output unwritable, 64 source past the \
             envelope, 65 input unreadable, and 62, 63, then 66..=81 one \
             Recognize err each, in its err order: shape, program value not \
             0..=255, value outside its width, divisor is zero, Int overflow, \
             const cycle, const count > 8, paren depth > 8, duplicate name, \
             call chain > 8, call arity mismatch, fn count > 8, param count > \
             4, let count > 4, carve/read/index past the envelope, record \
             count > 4, field count > 4, store count > 4)"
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

/// `ckc --container ck-test --work <work> run <dir> --stdlib src/cklang/stdlib`
/// — the one container drive this harness makes, and it drives exactly one
/// project: the self-hosted compiler, against ITS OWN stdlib root (owner
/// ruling, 2026-08-16: the standalone compiler takes `src/cklang/stdlib`;
/// the bootstrap and the old corpus keep `tests/corpus/stdlib`). No stdin is
/// piped, because the run being driven is a COMPILE: a corpus row's input
/// reaches the program it was pinned for on the host, at the emitted ELF's
/// fd 0 ([`run_emitted`]), and never through a container at all.
fn ck_run(work: &str, dir: &Path) -> std::process::ExitStatus {
    let stdlib = repo_root().join("src").join("cklang").join("stdlib");
    Command::new(ck_binary())
        .args([
            "--container",
            ck_driver::container::TEST_CONTAINER,
            "--work",
            work,
        ])
        .arg("run")
        .arg(dir)
        .arg("--stdlib")
        .arg(&stdlib)
        .status()
        .expect("spawn the `ckc` binary")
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

/// Removes this test's work subdir on drop — pass or fail, the machine is left
/// clean.
struct Teardown {
    work: String,
}

impl Teardown {
    fn new(work: &str) -> Self {
        Self {
            work: work.to_owned(),
        }
    }
}

impl Drop for Teardown {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(work_dir(&self.work));
    }
}
