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
//! # How it runs (rewritten 2026-08-18)
//!
//! It used to spawn `ckc` once per app — 106 processes — and, because each of
//! those paid a fresh stdlib parse, a `ckc serve` child and a Unix socket were
//! added to amortize it. That is a fix for a cost the spawning itself created:
//! this is a `ck_driver` test binary, so it *links the compiler*, and the
//! in-process stdlib memo (`matcher_eval`) shares one parse across the whole
//! sweep for free. The server, the socket and the `--serve` path are gone from
//! this gate, along with the nested `cargo build -p ckc` that `ck_binary`
//! carried.
//!
//! **Every app's program is run in ONE `docker exec`.** The technique is lifted
//! from the sibling CkLang repo's `scripts/corpus-selfhost.sh`, which does the
//! mirror of it — there the *compiler* is the container binary and emitted
//! programs run on the host; here the compiler is host Rust and the programs are
//! what run in Alpine. The shape is the same and so is the correctness argument,
//! which is the only thing that makes it legitimate:
//!
//! > every invocation is byte-for-byte the driver's exec — its own
//! > `/work/<key>/<app>/` cwd, stdin null, its own binary — and only the per-app
//! > container round-trip is amortized away.
//!
//! The bind-mount was always "the channel" (the 2026-05-28 lock in
//! [`ck_driver::container`]): the binary goes in through it and the meta stream
//! comes back out through it. Nothing in that design ever required one
//! `docker exec` per binary. A `plan` file goes in; a `verdicts` file and a
//! per-app `stdout`/`stderr` pair come back; ~150 client→daemon round-trips
//! collapse to one.
//!
//! Phases, in order: **plan** (read each `run.md`, compile, link — across the
//! bounded pool in `tests/common/mod.rs`), **run** (the single exec), then
//! **reconcile** (the freestanding invariant and the declaration, pooled again).
//! Both pools preserve app order, so the report reads identically every run.
//!
//! # What every app is held to, without declaring it
//!
//! The freestanding invariant is applied universally: empty `NEEDED`, no
//! undefined symbols, no `ck_rt` / `printf` / `malloc` / `__libc` symbol, and a
//! binary under [`ck_cktest::DEFAULT_BINARY_MAX`]. In the retired gates this was
//! an opt-in that 83 of 100 copied and 13 did not, with nothing recording
//! whether those 13 were principled exceptions or oversights. A gate you have to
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

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use ck_cktest::{ExitExpect, RunExpect, parse_run_md};

mod common;

/// Symbols whose presence proves the binary is not freestanding.
const FORBIDDEN_SYMBOLS: [&str; 4] = ["ck_rt", "printf", "malloc", "__libc"];

/// Seconds any one app may run inside the batch before `timeout` kills it.
///
/// The per-app `docker exec` this replaced needed no bound: a wedged app wedged
/// only its own round-trip, and the sweep's next app still started. A batch has
/// no such boundary — one non-terminating program would hold every app behind
/// it — so the bound the old shape got for free from its structure is restored
/// here explicitly. Generous by design: the slowest app in the tree measures
/// ~1.1 s, so this fires only for a program that has genuinely stopped making
/// progress, and it surfaces as a named HANG rather than a puzzling mismatch.
const APP_TIMEOUT_SECS: u32 = 60;

/// The exit code `timeout` reports when it killed the program. Named so the
/// reconciler can refuse to read it as a contract: a 124 the batch produced is a
/// hang, and saying "declared 0, observed 124" would invite somebody to write
/// `exit: 124` and bless a wedged app into the baseline.
const TIMEOUT_EXIT: i32 = 124;

#[test]
fn every_corpus_test_run_app_runs_as_declared() {
    let apps = run_apps();
    assert!(
        !apps.is_empty(),
        "tests/corpus_test_run/ holds no apps — the run gate would pass vacuously"
    );

    let stdlib = stdlib_root();
    let crt = ck_driver::link::find_crt().expect(
        "the freestanding crt `ck_start.o` beside the test executable — rebuild `ck_driver`",
    );
    let batch = Batch::new();

    // -- plan: contract, compile, link. Pooled; each app touches only its own
    //    subdir of the batch, so the work is independent by construction.
    let planned: Vec<Planned> = common::sweep(&apps, |app| {
        Some(Planned::build(app, &stdlib, &crt, &batch))
    });

    // -- run: ONE exec for every app that produced a binary.
    let verdicts = batch.run_all(&planned);

    // -- reconcile.
    let failures: Vec<String> =
        common::sweep(&planned, |planned| planned.reconcile(&batch, &verdicts));

    assert!(
        failures.is_empty(),
        "{} of {} corpus_test_run app(s) failed:\n\n{}",
        failures.len(),
        apps.len(),
        failures.join("\n\n"),
    );
}

/// One app, carried from planning through to reconciliation.
struct Planned {
    app: String,
    /// The parsed `run.md`, or the reason it could not be read. An unreadable
    /// contract is a failure in its own right, so it is carried rather than
    /// panicked on — one bad `run.md` must not hide the other 105 apps.
    declared: Result<RunExpect, String>,
    built: Built,
}

/// What the compile-and-link half produced for one app.
enum Built {
    /// A binary at `<batch>/<app>/<app>`, ready for the exec.
    Linked,
    /// The compiler refused. `ckc run` renders the error to stderr and exits 1
    /// (`ck_driver`'s `run_cmd`), so that pair IS this app's observed result —
    /// the same one the per-app spawn reported, produced without spawning.
    Refused { rendered: String },
    /// The contract could not be read, so nothing was attempted.
    NotAttempted,
}

impl Planned {
    /// Read the app's contract, compile its closure, and link it into the batch.
    fn build(app: &str, stdlib: &Path, crt: &Path, batch: &Batch) -> Self {
        let declared = read_declaration(app, &run_app_dir(app));
        if declared.is_err() {
            return Self {
                app: app.to_owned(),
                declared,
                built: Built::NotAttempted,
            };
        }
        let dir = batch.app_dir(app);
        std::fs::create_dir_all(&dir)
            .unwrap_or_else(|e| panic!("create the batch subdir {}: {e}", dir.display()));
        let built = match ck_driver::compile::compile_project_object(
            &run_app_dir(app),
            stdlib,
            ck_codegen::BackendOpt::default(),
        ) {
            Ok(object) => {
                match ck_driver::link::link_executable_freestanding_at(&object, crt, &dir, app) {
                    Ok(_) => Built::Linked,
                    Err(e) => Built::Refused {
                        rendered: format!("ckc: {e}"),
                    },
                }
            }
            Err(e) => Built::Refused {
                rendered: format!("{e}"),
            },
        };
        Self {
            app: app.to_owned(),
            declared,
            built,
        }
    }

    /// Compare what the app did against what its `run.md` declared. `None` when
    /// it matched.
    fn reconcile(&self, batch: &Batch, verdicts: &BTreeMap<String, i32>) -> Option<String> {
        let app = &self.app;
        let declared = match &self.declared {
            Ok(declared) => declared,
            Err(why) => return Some(why.clone()),
        };

        let linked = matches!(self.built, Built::Linked);
        let (exit, stdout, stderr) = match &self.built {
            Built::NotAttempted => return Some(format!("`{app}`: nothing was attempted")),
            Built::Refused { rendered } => (1, String::new(), rendered.clone()),
            Built::Linked => {
                let Some(&exit) = verdicts.get(app) else {
                    return Some(format!(
                        "`{app}`: the batch recorded no verdict for it, though its binary \
                         linked — a harness fault, not this app's"
                    ));
                };
                (
                    exit,
                    batch.captured(app, "stdout"),
                    batch.captured(app, "stderr"),
                )
            }
        };

        let mut problems = Vec::new();

        if linked && exit == TIMEOUT_EXIT {
            problems.push(format!(
                "  HUNG — killed after {APP_TIMEOUT_SECS}s by `timeout` inside the batch.\n    \
                 124 is `timeout`'s code, not one this app chose: do NOT write it into \
                 run.md.\n    stdout up to the kill was:\n{}",
                indent(&stdout)
            ));
        } else if !declared.exit.accepts(exit) {
            problems.push(format!(
                "  exit: declared `{}`, observed `{exit}`\n    \
                 to accept the new behavior, write `exit: {exit}` in {app}/run.md\n    \
                 stderr was:\n{}",
                declared.exit,
                indent(&stderr)
            ));
        }

        if let Some(want) = &declared.stdout
            && &stdout != want
        {
            problems.push(format!(
                "  stdout mismatch\n    declared: {want:?}\n    observed: {stdout:?}"
            ));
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
        let binary = batch.app_dir(app).join(app);
        if binary.is_file() {
            problems.extend(freestanding_problems(&binary, declared));
        } else if problems.is_empty() && matches!(declared.exit, ExitExpect::Code(_)) {
            problems.push(format!(
                "  no linked binary at {} — the app declared exit {} but produced nothing",
                binary.display(),
                declared.exit,
            ));
        }

        if problems.is_empty() {
            None
        } else {
            Some(format!("`{app}`:\n{}", problems.join("\n")))
        }
    }
}

/// The sweep's own subdirectory of the bind-mount root, and the single
/// `docker exec` over it.
///
/// One directory per sweep rather than per app: the container mounts the
/// bind-mount ROOT, so `<root>/<key>/<app>/` is visible inside as
/// `/work/<key>/<app>/` with no copy step — the same channel every run has
/// always used, addressed one level up so a whole sweep fits in it.
struct Batch {
    key: String,
    dir: PathBuf,
}

impl Batch {
    fn new() -> Self {
        let key = format!("ck-corpusrun-{}", std::process::id());
        let dir = ck_driver::run::work_dir_for(&key);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir)
            .unwrap_or_else(|e| panic!("create the batch dir {}: {e}", dir.display()));
        Self { key, dir }
    }

    /// `<batch>/<app>/` — this app's own cwd, binary and captured streams.
    fn app_dir(&self, app: &str) -> PathBuf {
        self.dir.join(app)
    }

    /// A stream the batch captured for `app`; empty when it wrote none.
    fn captured(&self, app: &str, stream: &str) -> String {
        std::fs::read(self.app_dir(app).join(stream))
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            .unwrap_or_default()
    }

    /// Run every linked app in ONE `docker exec` and read the verdicts back.
    ///
    /// The script is **generic** — it reads names off `plan` — so no app's
    /// identity is ever baked into shell source, and a name cannot be
    /// misquoted into a different command. Each program starts from its own
    /// directory with stdin closed and its streams redirected into the mount,
    /// which is exactly what `container::exec` does per app with `-w` and a null
    /// stdin; only the round-trip is amortized.
    fn run_all(&self, planned: &[Planned]) -> BTreeMap<String, i32> {
        let names: Vec<&str> = planned
            .iter()
            .filter(|p| matches!(p.built, Built::Linked))
            .map(|p| p.app.as_str())
            .collect();
        if names.is_empty() {
            return BTreeMap::new();
        }

        std::fs::write(self.dir.join("plan"), format!("{}\n", names.join("\n")))
            .expect("write the batch plan");
        std::fs::write(
            self.dir.join("batch.sh"),
            format!(
                r#": > verdicts
while IFS= read -r name; do
  [ -n "$name" ] || continue
  ( cd "$name" && exec timeout {APP_TIMEOUT_SECS} "./$name" ) </dev/null >"$name/stdout" 2>"$name/stderr"
  printf '%s\t%s\n' "$name" "$?" >> verdicts
done < plan
"#
            ),
        )
        .expect("write the batch script");

        ck_driver::container::ensure(
            ck_driver::container::TEST_CONTAINER,
            &ck_driver::run::work_root(),
        )
        .expect("start or attach the shared test container");

        let workdir = format!("/work/{}", self.key);
        let status = Command::new("docker")
            .args(["exec", "-w", &workdir, ck_driver::container::TEST_CONTAINER])
            .args(["/bin/sh", &format!("{workdir}/batch.sh")])
            .status()
            .expect("spawn `docker exec` for the batch");
        assert!(
            status.success(),
            "the batch `docker exec` failed ({status}) — every verdict would be missing, \
             so this is reported as one harness fault rather than as {} app failures",
            names.len()
        );

        let text = std::fs::read_to_string(self.dir.join("verdicts"))
            .expect("read the batch verdicts back off the mount");
        text.lines()
            .filter_map(|line| line.split_once('\t'))
            .filter_map(|(name, code)| {
                code.trim()
                    .parse()
                    .ok()
                    .map(|code: i32| (name.to_owned(), code))
            })
            .collect()
    }
}

impl Drop for Batch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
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

    // ONE `nm` answers both questions this used to spawn it twice for: an
    // undefined symbol is exactly a row whose type column is `U` (such a row has
    // no address, so `U` is its first field), and the forbidden names are looked
    // for in the same listing.
    let symbols = tool_output("nm", &[], binary);
    let undefined: Vec<&str> = symbols
        .lines()
        .filter(|line| line.split_whitespace().next() == Some("U"))
        .collect();
    if !undefined.is_empty() {
        problems.push(format!(
            "  freestanding: undefined symbols present:\n{}",
            indent(&undefined.join("\n"))
        ));
    }

    for forbidden in FORBIDDEN_SYMBOLS {
        if symbols.contains(forbidden) {
            problems.push(format!(
                "  freestanding: binary references `{forbidden}`, so it is not freestanding"
            ));
        }
    }

    let ceiling = declared.binary_ceiling();
    let size = std::fs::metadata(binary).map_or(0, |m| m.len());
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

/// The live stdlib every app compiles against. It stays in the READ tree
/// (`tests/corpus/stdlib`) — it is a library, not a runnable app.
fn stdlib_root() -> PathBuf {
    repo_root().join("tests").join("corpus").join("stdlib")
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
