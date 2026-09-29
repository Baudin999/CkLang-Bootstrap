//! `ckc run <file>.ck` — the end-to-end execution orchestration (slice F3).
//!
//! Ties the three responsibilities together without owning any of them: compile
//! the file's `main` to object bytes ([`crate::compile`]), link it into a per-run
//! subdir of the bind-mount ([`crate::link`]), and run it in the container
//! ([`crate::container`]), propagating the exit code. `docker` fixes a
//! container's mounts at creation, so the container mounts the bind-mount ROOT
//! (`work_root`) once; each run then lives in its own `<root>/<work_key>` subdir
//! (visible as `/work/<work_key>/` inside). Decoupling the run's subdir from the
//! container name is what lets many runs — every `cargo test` container gate —
//! share ONE long-lived container instead of each booting its own Alpine, while
//! staying isolated (distinct binaries, distinct meta streams).

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use ck_wire::MetaEvent;

use crate::meta::{META_STREAM_FILE, StreamReader};
use crate::{compile, container, link, progress};

/// What one `ckc run` did: the program's exit code, whether the container was
/// freshly started or reused, and where the binary was dropped. The gating
/// fixtures read `attach` (reuse) and `work_dir` (binary-in-`/work`).
#[derive(Debug)]
pub struct RunOutcome {
    /// The program's process exit code, propagated from inside the container.
    pub exit_code: i32,
    /// Whether this run started the container or attached to a running one.
    pub attach: container::Attach,
    /// This run's host subdir of the bind-mount root; the linked binary and its
    /// `meta.stream` live here (visible as `/work/<work_key>/` in the container).
    pub work_dir: PathBuf,
    /// The binary's file name (`/work/<work_key>/<binary_name>` in the container).
    pub binary_name: String,
}

/// A failure somewhere along the compile → link → run chain.
#[derive(Debug)]
pub enum RunError {
    /// The file failed to compile (front-end / type-check / codegen).
    Compile(compile::CompileError),
    /// The build-time `init` did not settle the fence (`crate::init`).
    Init(crate::init::InitError),
    /// Linking the object into a runnable binary failed.
    Link(link::LinkError),
    /// A `docker` orchestration step failed.
    Container(container::ContainerError),
    /// The session work directory could not be created.
    Io(std::io::Error),
    /// A run path (the app directory or the stdlib root) could not be resolved
    /// to a canonical filesystem path — it likely does not exist. Carries the
    /// offending path so the message can name it.
    PathResolve {
        path: PathBuf,
        source: std::io::Error,
    },
    /// The freestanding crt (`ck_start.o`) was not found next to the `ckc`
    /// executable.
    NoCrt,
}

impl std::fmt::Display for RunError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Compile(e) => write!(f, "{e}"),
            Self::Init(e) => write!(f, "{e}"),
            Self::Link(e) => write!(f, "ckc: {e}"),
            Self::Container(e) => write!(f, "ckc: {e}"),
            Self::Io(e) => write!(f, "ckc: could not create the work directory: {e}"),
            Self::PathResolve { path, source } => {
                write!(f, "ckc: could not resolve `{}`: {source}", path.display())
            }
            Self::NoCrt => write!(
                f,
                "ckc: the freestanding crt `ck_start.o` was not found next to `ckc` — rebuild `ck_driver`"
            ),
        }
    }
}

impl std::error::Error for RunError {}

/// Compile, link, and run `path`'s `main` inside the container `container_name`,
/// starting that container if it is not already up.
///
/// # Errors
/// [`RunError`] if any stage fails. A non-zero *program* exit is reported in
/// [`RunOutcome::exit_code`], not as an error.
pub fn run_file(
    path: &Path,
    container_name: &str,
    work_key: &str,
    opt: ck_codegen::BackendOpt,
    interactive: bool,
) -> Result<RunOutcome, RunError> {
    progress::compiling();
    let compile_start = Instant::now();
    let object = compile::compile_main_object(path, opt).map_err(RunError::Compile)?;
    link_and_run(
        &object,
        binary_name_for(path),
        container_name,
        work_key,
        compile_start,
        interactive,
    )
}

/// Compile, link, and run the **project closure** rooted at directory `dir`
/// (app + injected `stdlib_root`, **L6**) inside `container_name`, starting that
/// container if it is not already up. The app's entry `actor` is auto-spawned
/// at boot (order-5a); its spawn body is not executed this slice, so a program
/// that logs prints nothing yet — only its lifecycle reaches the meta stream.
///
/// Both `dir` and `stdlib_root` are **canonicalized** first: the loader stores
/// each module under a path joined onto its (lexically-normalized) root, while
/// the closure cascade filters app-owned files by `starts_with(app_root)` — so a
/// user-supplied *relative* path (the normal `ckc run tests/corpus/helloWorld`
/// invocation), or one with `.`/`..`/a trailing slash, must be resolved to the
/// same canonical form on both sides or the filter matches nothing and no entry
/// actor is found. Canonicalizing at this boundary makes the run path robust to
/// any spelling of the same directory.
///
/// # Errors
/// [`RunError::PathResolve`] if `dir` or `stdlib_root` cannot be canonicalized
/// (most often: it does not exist); otherwise [`RunError`] if any stage fails. A
/// non-zero *program* exit is reported in [`RunOutcome::exit_code`], not as an
/// error.
pub fn run_project(
    dir: &Path,
    stdlib_root: &Path,
    container_name: &str,
    work_key: &str,
    opt: ck_codegen::BackendOpt,
    interactive: bool,
) -> Result<RunOutcome, RunError> {
    let dir = canonicalize(dir)?;
    let stdlib_root = canonicalize(stdlib_root)?;
    crate::init::settle_and_echo(&dir, &stdlib_root, opt).map_err(RunError::Init)?;
    progress::compiling();
    let compile_start = Instant::now();
    let object =
        compile::compile_project_object(&dir, &stdlib_root, opt).map_err(RunError::Compile)?;
    link_and_run(
        &object,
        binary_name_for(&dir),
        container_name,
        work_key,
        compile_start,
        interactive,
    )
}

/// [`run_project`], but with the **compile** done by a resident `ckc serve` at
/// `socket` instead of in this process (`ckc run <dir> --serve`).
///
/// Only `main`'s compile moves. `init` settles the fence here, as in
/// [`run_project`], because it reads and writes the project directory, which
/// is this process's. Linking, the container, the work dir and the meta
/// stream stay here, because none of them has in-process state for residency to
/// hold: the linker is a fresh subprocess per call, and the container is where
/// the *user* is, not where the compiler is. So this function is [`run_project`]
/// with one line replaced, and the progress narration, the timing span and the
/// outcome are the same values from the same code.
///
/// A compile that *failed* comes back as diagnostics on the answer's stderr with
/// a non-zero code — not as a transport error — so it is re-raised as the
/// [`RunError::Compile`] the local path would have raised, carrying the server's
/// rendered text verbatim.
///
/// # Errors
/// [`RunError::PathResolve`] if `dir`/`stdlib_root` cannot be canonicalized;
/// [`RunError::Compile`] for a refused or failed transaction (including "no
/// server is listening"); otherwise [`RunError`] if link or container fails.
pub fn run_project_served(
    dir: &Path,
    stdlib_root: &Path,
    container_name: &str,
    work_key: &str,
    opt: ck_codegen::BackendOpt,
    interactive: bool,
    socket: &Path,
) -> Result<RunOutcome, RunError> {
    let dir = canonicalize(dir)?;
    let stdlib_root = canonicalize(stdlib_root)?;
    crate::init::settle_and_echo(&dir, &stdlib_root, opt).map_err(RunError::Init)?;
    progress::compiling();
    let compile_start = Instant::now();
    let answer = crate::serve::request_object(socket, &dir, &stdlib_root, opt)
        .map_err(|message| RunError::Compile(compile::CompileError::FrontEnd(message)))?;
    if answer.code != 0 || answer.artifact.is_empty() {
        // The server already rendered this exactly as the local path renders it;
        // re-rendering would only risk a second spelling of the same failure.
        return Err(RunError::Compile(compile::CompileError::FrontEnd(
            answer.stderr.trim_end().to_owned(),
        )));
    }
    link_and_run(
        &answer.artifact,
        binary_name_for(&dir),
        container_name,
        work_key,
        compile_start,
        interactive,
    )
}

/// What one `ckc test` run produced: the meta events the floor emitted (the
/// `TestStarted` / `AssertEvaluated` / `TestPassed`|`TestFailed` observations the
/// harness reconciles) and the binary's exit code (the failed-test count).
#[derive(Debug)]
pub struct TestRunOutcome {
    /// The meta observations, in emission order.
    pub events: Vec<MetaEvent>,
    /// The test binary's process exit code (the number of failed tests).
    pub exit_code: i32,
    /// This run's host subdir of the bind-mount root (holds `meta.stream`).
    pub work_dir: PathBuf,
}

/// Compile, link, and run the app's `test fn`s rooted at directory `dir`
/// (app + injected `stdlib_root`) inside `container_name`, then read back the
/// meta stream the floor emitted for reconciliation (`docs/testing.md`).
///
/// The test binary is freestanding like every other: its lifecycle is the
/// lowered CkLang test floor (`Test.ck` / `Assert.ck`), not a Rust runtime.
///
/// **Each verdict is a body's own.** `Test::run_one` dispatches the compiled
/// body through `Floor::call_indirect` between `TestStarted` and the
/// failed-flag read, so a test reports passed only when it ran and no soft
/// assert failed (see `compile::testfloor`).
///
/// # Errors
/// [`RunError::PathResolve`] if `dir` / `stdlib_root` cannot be canonicalized;
/// otherwise [`RunError`] if any compile / link / container stage fails.
pub fn run_tests(
    dir: &Path,
    stdlib_root: &Path,
    container_name: &str,
    work_key: &str,
    opt: ck_codegen::BackendOpt,
) -> Result<TestRunOutcome, RunError> {
    let dir = canonicalize(dir)?;
    let stdlib_root = canonicalize(stdlib_root)?;
    progress::compiling();
    let compile_start = Instant::now();
    let object =
        compile::compile_tests_object(&dir, &stdlib_root, opt).map_err(RunError::Compile)?;
    let outcome = link_and_run(
        &object,
        binary_name_for(&dir),
        container_name,
        work_key,
        compile_start,
        // A `ckc test` run never reads a terminal — stdin stays null.
        false,
    )?;
    let events = read_meta_stream(&outcome.work_dir.join(META_STREAM_FILE));
    Ok(TestRunOutcome {
        events,
        exit_code: outcome.exit_code,
        work_dir: outcome.work_dir,
    })
}

/// The peak arena `ArenaHighWater` (in bytes) this run recorded in `work_dir`'s
/// meta stream — the **measured** figure the `--mem` report prints beside the
/// calculated per-actor size. Reads the stream and takes the max high-water across
/// every actor's record (the entry actor's, when it is the only one that
/// allocates). `None` when no `ArenaHighWater` record was observed. A pure READ of
/// the meta substrate (meta = observation) — the flag emits nothing.
#[must_use]
pub fn measured_high_water(work_dir: &Path) -> Option<u64> {
    let events = read_meta_stream(&work_dir.join(META_STREAM_FILE));
    measured_high_water_in(&events)
}

/// The peak `ArenaHighWater` (in bytes) across already-read meta `events` — the
/// `ckc test` path, which carries its events in [`TestRunOutcome::events`] rather
/// than a work-dir stream to re-read.
#[must_use]
pub fn measured_high_water_in(events: &[MetaEvent]) -> Option<u64> {
    events
        .iter()
        .filter_map(|e| match e {
            MetaEvent::ArenaHighWater { bytes, .. } => Some(*bytes),
            _ => None,
        })
        .max()
}

/// How long to keep polling a stream that has produced **no record at all**.
///
/// Separate from [`STREAM_SETTLE_CAP`] because the two wait for different
/// things, and conflating them made an empty stream cost a flat five seconds.
/// The old loop's exit test was `!grew && !events.is_empty()`, which is
/// unreachable while `events` is empty — so a run that emitted nothing could
/// only ever leave by the deadline, sleeping 20 ms at a time until it expired.
///
/// A stream is legitimately empty whenever the program had nothing to observe:
/// a bare `fn main` boots no actor, and a `ckc test` app with no `test fn`
/// starts none. Those runs are not slow, they are **finished** — the exec is
/// synchronous, so by the time this is called the program has already exited
/// and written everything it was going to write. What remains to wait for is
/// only the mount becoming visible host-side, which is what this grace covers.
const STREAM_FIRST_RECORD_GRACE: Duration = Duration::from_millis(250);

/// The hard cap on the whole read once records **have** started arriving — the
/// original five seconds, unchanged, guarding a stream that keeps growing (or a
/// filesystem that keeps stuttering) from spinning forever.
const STREAM_SETTLE_CAP: Duration = Duration::from_secs(5);

/// Read every meta record the floor wrote for a finished run. The container exec
/// is synchronous and the floor flushes each record, so a short poll settles the
/// full stream; the deadlines above guard against filesystem latency.
fn read_meta_stream(path: &Path) -> Vec<MetaEvent> {
    let mut reader = StreamReader::new(path);
    let start = Instant::now();
    let mut events = Vec::new();
    loop {
        let batch = reader.poll();
        let grew = !batch.is_empty();
        events.extend(batch);
        let waited = start.elapsed();
        if waited >= STREAM_SETTLE_CAP {
            return events;
        }
        if !grew {
            // The stream did not grow this poll. If it ever carried a record it
            // has settled; if it never has, only the grace above is owed —
            // "empty" and "not ready yet" are different answers and this is the
            // line that tells them apart.
            if !events.is_empty() || waited >= STREAM_FIRST_RECORD_GRACE {
                return events;
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Resolve `path` to its canonical, absolute form, mapping the failure to
/// [`RunError::PathResolve`] with the offending path attached.
fn canonicalize(path: &Path) -> Result<PathBuf, RunError> {
    std::fs::canonicalize(path).map_err(|source| RunError::PathResolve {
        path: path.to_path_buf(),
        source,
    })
}

/// Link `object` into this run's `<work root>/<work_key>` subdir as
/// `binary_name`, ensure the container is up (mounting the root), exec the binary
/// at `/work/<work_key>/<binary_name>`, and return the outcome. The shared tail
/// of [`run_file`] and [`run_project`] — only the object's *source* differs.
///
/// Narrates each stage to stderr ([`crate::progress`]): `compile_start` is the
/// instant the caller began compiling, so linking folds into the reported
/// compile-and-link span (the point the executable exists); the container step
/// is timed around its stage. The program's own execution is *not* taken from
/// the `docker exec` wall-clock (which also pays process-spawn and container-I/O
/// overhead) — it is read back from the floor's own observation on the meta
/// stream ([`crate::meta::observed_app_runtime`]), the honest program runtime.
/// When the binary emitted no meta span (a bare `fn main` boots no actor), the
/// reporter instead derives a clearly-marked *estimate*: this exec's wall-clock
/// minus a no-op-exec baseline measured adjacent to it
/// ([`crate::container::exec_baseline`], [`progress::AppTiming`]).
fn link_and_run(
    object: &[u8],
    binary_name: String,
    container_name: &str,
    work_key: &str,
    compile_start: Instant,
    interactive: bool,
) -> Result<RunOutcome, RunError> {
    let work_dir = work_dir_for(work_key);
    std::fs::create_dir_all(&work_dir).map_err(RunError::Io)?;
    // FS8: the one link mode — `-nostdlib -static` against `ck_start.o`.
    let crt = link::find_crt().ok_or(RunError::NoCrt)?;
    let binary_path = link::link_executable_freestanding_at(object, &crt, &work_dir, &binary_name)
        .map_err(RunError::Link)?;
    progress::compiled(compile_start.elapsed(), &binary_path);

    let container_start = Instant::now();
    // Mount the bind-mount ROOT (not this run's subdir) so ONE container can host
    // every run's `/work/<work_key>/` subdir — the shared-container reuse that
    // keeps `cargo test` from booting an Alpine per gate. `docker` pins a
    // container's mounts at creation, so the root must be the mount; the per-run
    // subdir is selected at exec time.
    let attach = container::ensure(container_name, &work_root()).map_err(RunError::Container)?;
    progress::container(attach, container_start.elapsed());
    progress::running(&binary_name);

    // Clear any prior run's meta stream so the observed app-runtime span (read
    // back below) covers only *this* run. The file lives in the bind-mount and
    // the container reuses it across runs (the floor opens it append-only), so
    // without this reset the derived span would stretch from the first-ever run.
    let meta_path = work_dir.join(crate::meta::META_STREAM_FILE);
    drop(std::fs::remove_file(&meta_path));

    let exec_start = Instant::now();
    // Interactive runs (`ckc run --interactive`) attach the driver's stdin to the
    // container process (docker exec `-i` + inherited stdin); every other run keeps
    // the historical null-stdin path byte-for-byte.
    let exit_code = if interactive {
        container::exec_interactive(container_name, work_key, &binary_name)
    } else {
        container::exec(container_name, work_key, &binary_name)
    }
    .map_err(RunError::Container)?;
    let round_trip = exec_start.elapsed();
    // The honest program-runtime figure comes from what the floor observed on
    // the meta stream (first spawn → last despawn), not this host-side
    // `docker exec` wall-clock — which also pays orchestration overhead.
    let app_runtime = crate::meta::observed_app_runtime(&meta_path);
    // A bare `fn main` emits no meta events (no actor boots, so nothing stamps
    // the meta timestamps), leaving `app_runtime` empty and the user staring at
    // a round-trip dominated by ~28ms of docker-exec plumbing. For that case
    // ONLY, time a no-op exec of the same container right next to the app exec
    // ([`container::exec_baseline`]) so the reporter can derive an honest,
    // clearly-marked estimate (round-trip minus baseline). The meta-observed
    // path never pays this extra exec; a failed baseline degrades to no
    // estimate line, never to an error.
    let exec_baseline = if app_runtime.is_none() {
        container::exec_baseline(container_name).ok()
    } else {
        None
    };
    // The raw byte size of the actual linked binary that just ran — the
    // human-facing proof of the freestanding floor: low-KB static ELFs
    // (the pre-FS8 libc binaries were ~2.1 MB). Measured after link.
    let binary_bytes = std::fs::metadata(&binary_path).map(|m| m.len()).ok();
    progress::finished(
        progress::AppTiming::derive(app_runtime, round_trip, exec_baseline),
        round_trip,
        binary_bytes,
    );
    Ok(RunOutcome {
        exit_code,
        attach,
        work_dir,
        binary_name,
    })
}

/// The bind-mount ROOT (`<temp>/ck-work`): the directory a container mounts at
/// `/work`. Every run's per-run subdir lives under here, so one container that
/// mounts this root can host many runs' binaries and meta streams at once.
#[must_use]
pub fn work_root() -> PathBuf {
    std::env::temp_dir().join("ck-work")
}

/// The per-run bind-mount host subdir: `<work root>/<work_key>`. The compiler
/// drops this run's binary and `meta.stream` here; inside the shared container it
/// is visible as `/work/<work_key>/`. Keying by `work_key` (not the container
/// name) is what lets gates share ONE container while staying isolated — each
/// picks a unique `work_key`.
#[must_use]
pub fn work_dir_for(work_key: &str) -> PathBuf {
    work_root().join(work_key)
}

/// The binary name for a source path: its file stem (`main.ck` → `main`),
/// falling back to `program` for a pathological stem.
fn binary_name_for(path: &Path) -> String {
    path.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("program")
        .to_owned()
}
