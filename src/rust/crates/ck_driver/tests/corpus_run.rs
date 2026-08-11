//! **The** run gate for `tests/corpus_test_run/` — one data-driven sweep that
//! compiles, runs, and checks every app in the tree.
//!
//! # Why this file replaces ~90 others
//!
//! Whether a corpus app was ever *run* used to depend on whether somebody had
//! written it a bespoke `<app>_run.rs`. That made coverage invisible: the only
//! way to answer "is this app executed by the suite?" was to grep the test
//! directory and hope the app's name appeared as a string literal. It also made
//! the gate enormous and almost entirely redundant — across the 100 retired
//! files, `repo_root` / `ck_binary` / `unique_name` / `find_near_exe` /
//! `struct Teardown` each appeared **98 times**, the forbidden-symbol list 83
//! times, the 100 KiB bound 82 times, and `EXPECTED_EXIT = 42` **70 times**.
//! ~21,700 lines carried, per app, about one number.
//!
//! So the number is now the artifact. Membership is **structural** — an app is
//! run because it is a directory in `tests/corpus_test_run/`, and there is no
//! manifest, no list, and no attribute that can omit one (the same
//! no-silent-caps principle `corpus.rs` states: nothing can be left out because
//! nothing is enumerated by hand). Its contract is a co-located `run.md`
//! holding a ```` ```run ```` block, parsed by [`ck_cktest::parse_run_md`].
//!
//! # The split
//!
//! - `tests/corpus/` — apps that exist to be **read**: syntax references, and
//!   the `*_trapped` apps that by construction cannot produce a binary.
//!   Compile-checked by `corpus.rs`; never run.
//! - `tests/corpus_test_run/` — apps that must **work**. Compile-checked by the
//!   same `corpus.rs` sweep, and additionally run here.
//!
//! # What every app is held to, without declaring it
//!
//! The freestanding invariant is applied universally: empty `NEEDED`, empty
//! `nm -u`, no `ck_rt` / `printf` / `malloc` / `__libc` symbol, and a binary
//! under [`ck_cktest::DEFAULT_BINARY_MAX`]. In the retired gates this was an
//! opt-in that 83 of 100 copied and 13 did not, with nothing recording whether
//! those 13 were principled exceptions or oversights. A gate you have to
//! remember to opt into is off by default; this one cannot be forgotten.
//!
//! # Reporting
//!
//! Failures are collected across the whole sweep and reported together, so one
//! run tells you everything that is broken rather than the first thing. Each
//! mismatch prints **the exact `run.md` line to write**, which is what keeps the
//! declaration from going stale: landing a change that moves an exit code forces
//! the record to move in the same commit.
//!
//! Docker and host binutils are hard requirements, as they are for the corpus
//! itself, so this is not `#[ignore]`d.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Once;
use std::time::{Duration, Instant};

use ck_cktest::{ExitExpect, RunExpect, parse_run_md};

/// Symbols whose presence proves the binary is not freestanding.
const FORBIDDEN_SYMBOLS: [&str; 4] = ["ck_rt", "printf", "malloc", "__libc"];

/// How long to wait for the resident compiler to bind its socket.
const BIND_TIMEOUT: Duration = Duration::from_secs(60);

#[test]
fn every_corpus_test_run_app_runs_as_declared() {
    let apps = run_apps();
    assert!(
        !apps.is_empty(),
        "tests/corpus_test_run/ holds no apps — the run gate would pass vacuously"
    );

    // ONE resident compiler for the whole sweep (`ckc serve`), so the stdlib is
    // parsed once instead of once per app. Measured over 6 apps: 1.187s -> 0.781s
    // wall, and 0.837s -> 0.111s of user CPU (7.5x less). Wall clock is dominated
    // by `docker exec`, so the CPU figure is the real saving — and on a 32-core
    // box with one owner sitting in front of it, CPU is the number that matters.
    //
    // The socket is explicit rather than the build-id default: a gate must not
    // attach to (or be disturbed by) whatever server the developer happens to
    // have running.
    let socket = std::env::temp_dir().join(format!("ck-corpusrun-{}.sock", std::process::id()));
    let mut server = Server::start(&socket);

    // Sequential by construction. Each app links a binary and issues a `docker
    // exec`; fanning ~90 of those out concurrently would swamp the machine.
    let mut failures = Vec::new();
    for app in &apps {
        if let Err(why) = check_app(app, &socket) {
            failures.push(why);
        }
    }

    // A server that died mid-sweep would make every app after it fail for a
    // reason that has nothing to do with the app. Say so plainly.
    if let Some(status) = server.0.try_wait().expect("poll the resident compiler") {
        panic!(
            "the `ckc serve` child exited ({status}) during the sweep, so the \
             {} failure(s) below are not trustworthy:\n\n{}",
            failures.len(),
            failures.join("\n\n"),
        );
    }
    drop(server);

    assert!(
        failures.is_empty(),
        "{} of {} corpus_test_run app(s) failed:\n\n{}",
        failures.len(),
        apps.len(),
        failures.join("\n\n"),
    );
}

/// Compile, run, and check one app against its `run.md`.
fn check_app(app: &str, socket: &Path) -> Result<(), String> {
    let dir = run_app_dir(app);
    let declared = read_declaration(app, &dir)?;

    let work = format!("ck-corpusrun-{}-{app}", std::process::id());
    let _guard = Teardown::new(&work);
    let (exit, stdout, stderr) = run_ck(&work, &dir, socket);

    let mut problems = Vec::new();

    if !declared.exit.accepts(exit) {
        problems.push(format!(
            "  exit: declared `{}`, observed `{exit}`\n    \
             to accept the new behavior, write `exit: {exit}` in {app}/run.md\n    \
             stderr was:\n{}",
            declared.exit,
            indent(&stderr)
        ));
    }

    if let Some(want) = &declared.stdout {
        if &stdout != want {
            problems.push(format!(
                "  stdout mismatch\n    declared: {want:?}\n    observed: {stdout:?}"
            ));
        }
    }

    for needle in &declared.stdout_contains {
        if !stdout.contains(needle.as_str()) {
            problems.push(format!(
                "  stdout must contain {needle:?}, but was:\n{}",
                indent(&stdout)
            ));
        }
    }

    for needle in &declared.stderr_contains {
        if !stderr.contains(needle.as_str()) {
            problems.push(format!(
                "  stderr must contain {needle:?}, but was:\n{}",
                indent(&stderr)
            ));
        }
    }

    // The binary only exists if the compile succeeded; a failed compile is
    // already reported by the exit mismatch above, so don't pile on.
    //
    // `exit: nonzero` means "this must not succeed" and says nothing about
    // WHERE it fails — `config_di_ambiguous` is an unresolvable provider tie, so
    // failing at compile time and producing no binary IS the contract. Only a
    // declaration naming a specific code implies the program got far enough to
    // return one, and so implies a binary.
    let binary = ck_driver::run::work_dir_for(&work).join(app);
    if binary.is_file() {
        problems.extend(freestanding_problems(&binary, &declared));
    } else if problems.is_empty() && matches!(declared.exit, ExitExpect::Code(_)) {
        problems.push(format!(
            "  no linked binary at {} — the app declared exit {} but produced nothing",
            binary.display(),
            declared.exit,
        ));
    }

    if problems.is_empty() {
        Ok(())
    } else {
        Err(format!("`{app}`:\n{}", problems.join("\n")))
    }
}

/// The universal freestanding invariant, applied to every app in the tree.
fn freestanding_problems(binary: &Path, declared: &RunExpect) -> Vec<String> {
    let mut problems = Vec::new();

    let dynamic = tool_output("readelf", &["-d"], binary);
    if dynamic.contains("NEEDED") {
        problems.push(format!(
            "  freestanding: a static ELF must have no `NEEDED` entries; `readelf -d` was:\n{}",
            indent(&dynamic)
        ));
    }

    let undefined = tool_output("nm", &["-u"], binary);
    if !undefined.trim().is_empty() {
        problems.push(format!(
            "  freestanding: undefined symbols present; `nm -u` was:\n{}",
            indent(&undefined)
        ));
    }

    let symbols = tool_output("nm", &[], binary);
    for forbidden in FORBIDDEN_SYMBOLS {
        if symbols.contains(forbidden) {
            problems.push(format!(
                "  freestanding: binary references `{forbidden}`, so it is not freestanding"
            ));
        }
    }

    let ceiling = declared.binary_ceiling();
    let size = std::fs::metadata(binary).map(|m| m.len()).unwrap_or(0);
    if size > ceiling {
        problems.push(format!(
            "  size: {size} bytes exceeds the {ceiling}-byte ceiling\n    \
             if the growth is intended and justified, raise it with \
             `binary_max: {size}` AND say why in the run.md prose"
        ));
    }

    problems
}

/// Read and parse an app's `run.md`. Its absence is a failure, not a skip: an
/// app in this tree with no declared contract is an app nobody gated.
fn read_declaration(app: &str, dir: &Path) -> Result<RunExpect, String> {
    let path = dir.join("run.md");
    let text = std::fs::read_to_string(&path).map_err(|e| {
        format!(
            "`{app}`: cannot read {} ({e}).\n  Every app in tests/corpus_test_run/ \
             must declare its runtime contract in a `run.md` holding a ```run block. \
             An app that only needs to be read belongs in tests/corpus/.",
            path.display()
        )
    })?;
    parse_run_md(&text).map_err(|e| format!("`{app}/run.md`: {e}"))
}

/// Every app directory under `tests/corpus_test_run/`, sorted. Directory
/// iteration IS the membership rule — see the module docs.
fn run_apps() -> Vec<String> {
    let root = corpus_test_run_root();
    let mut apps: Vec<String> = std::fs::read_dir(&root)
        .unwrap_or_else(|e| panic!("read {}: {e}", root.display()))
        .filter_map(Result::ok)
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    apps.sort();
    apps
}

// -- harness -----------------------------------------------------------------

/// `ckc --container <shared> --work <name> run <app> --stdlib <live> --serve
/// --socket <sock>`, returning `(exit_code, stdout, stderr)`. The compilation
/// transaction runs on the resident server; this process still links and runs.
fn run_ck(work: &str, app: &Path, socket: &Path) -> (i32, String, String) {
    let output = Command::new(ck_binary())
        .args([
            "--container",
            ck_driver::container::TEST_CONTAINER,
            "--work",
            work,
            "run",
        ])
        .arg(app)
        .arg("--stdlib")
        .arg(stdlib_root())
        .arg("--serve")
        .arg("--socket")
        .arg(socket)
        .output()
        .expect("spawn the `ckc` binary");
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// The live stdlib every app compiles against. It stays in the READ tree
/// (`tests/corpus/stdlib`) — it is a library, not a runnable app.
fn stdlib_root() -> PathBuf {
    repo_root().join("tests").join("corpus").join("stdlib")
}

/// The resident compiler for this sweep, reaped on drop.
struct Server(Child);

impl Server {
    /// Spawn `ckc serve` on `socket` and block until it accepts a connection.
    fn start(socket: &Path) -> Self {
        let _ = std::fs::remove_file(socket);
        let child = Command::new(ck_binary())
            .arg("serve")
            .arg("--socket")
            .arg(socket)
            .arg("--stdlib")
            .arg(stdlib_root())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn `ckc serve`");
        let mut server = Self(child);
        server.await_bind(socket);
        server
    }

    fn await_bind(&mut self, socket: &Path) {
        let deadline = Instant::now() + BIND_TIMEOUT;
        loop {
            if std::os::unix::net::UnixStream::connect(socket).is_ok() {
                return;
            }
            if let Some(status) = self.0.try_wait().expect("poll `ckc serve`") {
                panic!(
                    "`ckc serve` exited ({status}) before binding {}",
                    socket.display()
                );
            }
            assert!(
                Instant::now() < deadline,
                "`ckc serve` never bound {} within {BIND_TIMEOUT:?}",
                socket.display()
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        drop(self.0.kill());
        drop(self.0.wait());
    }
}

/// Run a host binutils tool over the binary and return its stdout.
fn tool_output(tool: &str, args: &[&str], binary: &Path) -> String {
    let out = Command::new(tool)
        .args(args)
        .arg(binary)
        .output()
        .unwrap_or_else(|e| panic!("spawn `{tool}`: {e}"));
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Indent a captured stream so it reads as a block inside the failure report.
fn indent(text: &str) -> String {
    text.lines()
        .map(|l| format!("      {l}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Removes this app's work subdir on drop. The shared container persists across
/// gates, so teardown only reclaims per-app state.
struct Teardown {
    name: String,
}

impl Teardown {
    fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
        }
    }
}

impl Drop for Teardown {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(ck_driver::run::work_dir_for(&self.name));
    }
}

/// `<repo>/tests/corpus_test_run/`.
fn corpus_test_run_root() -> PathBuf {
    repo_root().join("tests").join("corpus_test_run")
}

/// `<repo>/tests/corpus_test_run/<app>/`.
fn run_app_dir(app: &str) -> PathBuf {
    corpus_test_run_root().join(app)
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

/// Build (once) and locate the `ckc` binary.
fn ck_binary() -> PathBuf {
    static BUILD: Once = Once::new();
    BUILD.call_once(|| {
        let workspace = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .expect("workspace root from ck_driver manifest dir")
            .to_path_buf();
        let ok = Command::new(env!("CARGO"))
            .args(["build", "-p", "ckc"])
            .current_dir(&workspace)
            .status()
            .is_ok_and(|s| s.success());
        assert!(ok, "failed to build the `ckc` binary");
    });
    find_near_exe("ckc").expect("`ckc` binary next to the test executable")
}

/// Search the test executable's ancestor directories for a sibling file `name`.
fn find_near_exe(name: &str) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.ancestors()
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}
