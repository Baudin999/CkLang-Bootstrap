//! The **served-equivalence gate** — the resident-compilation property, asserted
//! through the `ckc serve` socket rather than through in-process calls.
//!
//! Its sibling `resident_equivalence.rs` pins the property:
//!
//! > An artifact compiled by a resident (long-lived, already-used) process must
//! > be **byte-identical** to one compiled by a fresh process.
//!
//! and establishes it by compiling several projects back-to-back inside one
//! process. That is the right shape for the *mechanism* (the per-process stdlib
//! memo), and it is not enough for the *product*. `ckc serve` adds a whole layer
//! between a caller and that mechanism — a socket, a frame format, a request that
//! carries paths and the caller's cwd and style, a server whose own environment
//! differs from the client's — and every one of those is a place the answer can
//! change without the compiler changing. This gate asserts the same property
//! across that layer, on the same corpus entries, so the two cannot diverge.
//!
//! # What this catches that the sibling cannot
//!
//! 1. **A transaction answered from the server's ambient state instead of the
//!    caller's.** The `check` legs are the sharp end: diagnostics render paths
//!    relative to a cwd and colour to a terminal, and the server has neither of
//!    the caller's. A regression that dropped `cwd` or `bold` from the request
//!    would leave objects byte-identical and every existing gate green. Both
//!    fields are driven *explicitly*, at both values for `bold` — a leg that only
//!    ever sends `plain` cannot tell a carried field from a dropped one, and one
//!    that sampled the harness's own terminal would answer differently depending
//!    on whether the suite was run from a tty.
//! 2. **A path mangled in transit.** The wire carries roots as OS bytes; a lossy
//!    conversion, or a field read one position off, lands on a different project
//!    or on none.
//! 3. **Residency across the socket.** Every transaction below runs on ONE server
//!    process, so an entry compiled at transaction 0 and again at transaction 6 —
//!    with five other transactions of two other projects in between — must agree
//!    with each other *and* with a cold process.
//! 4. **The `--opt` word round-trip.** `speed` and `none` cross as words and are
//!    parsed back by `BackendOpt::from_flag`; the two levels must produce two
//!    *different* objects, each equal to its own fresh baseline. A round-trip that
//!    collapsed to the default would otherwise be invisible.
//!
//! # Anti-fake-gate
//!
//! Byte-equality gates fail open. Before a single comparison, [`assert_probative`]
//! establishes that the artifacts being compared are non-empty, that different
//! entries emit *different* objects, and that the two `--opt` levels emit
//! different objects — i.e. that this gate is capable of seeing a difference at
//! all. And the check legs compare one app that is **clean** against one that
//! raises real diagnostics, so "every answer is empty" cannot pass.
//!
//! Its precondition is deterministic emission (`a224d90`): cross-process byte
//! comparison means nothing until the compiler emits deterministically. If
//! `reproducible_emit` is also red, fix that first — the fresh-vs-served legs here
//! inherit its failure.
//!
//! Cost: 1 server child, 4 fresh children, 18 served transactions, no container.

use std::collections::BTreeSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use ck_driver::compile::BackendOpt;

/// The corpus entries this gate compiles, and why these.
///
/// The first three are its sibling's, for its sibling's reason: all three are
/// drawn from the 45 entries that emitted differently on every run before
/// `a224d90`, so they demonstrably *move* when the compiler's internal ordering
/// moves — an entry insensitive to one perturbation is a poor detector of any
/// other. They also cover distinct shapes: `counter` (actors + compile-time
/// dispatch), `records_04` (a whole record crossing the actor boundary both ways),
/// `tensor_backprop` (a large multi-module tensor closure).
const ENTRIES: &[&str] = &["counter", "records_04", "tensor_backprop"];

/// The entry whose `check` raises **real diagnostics** (429 bytes of rendered
/// output, seven windows). The clean entries above prove a served check can say
/// "is clean"; only this one proves it can render a diagnostic — which is where
/// the caller's cwd and style actually reach the bytes.
const TRAPPED: &str = "algorithms_Dijkstra_trapped";

/// The served object transactions, in order, on ONE server. `counter` appears at
/// index 0 (the first transaction this server ever ran) and again at index 3;
/// `records_04` at 1 and 4 — so each has a witness on both sides of "the server
/// has been used". Indices 5..8 repeat the three entries in the **opposite**
/// order, which is the order-dependence axis.
const SERVED: &[&str] = &[
    "counter",
    "records_04",
    "tensor_backprop",
    "counter",
    "records_04",
    "tensor_backprop",
    "records_04",
    "counter",
];

/// Child mode: `server` runs the resident compiler, `fresh` runs one cold
/// process's worth of compiles and checks.
const CHILD_ROLE: &str = "CK_SERVE_GATE_ROLE";
/// Child mode: the socket to bind (server) — also how the parent finds it.
const CHILD_SOCKET: &str = "CK_SERVE_GATE_SOCKET";
/// Child mode: the stdlib root.
const CHILD_STDLIB: &str = "CK_SERVE_GATE_STDLIB";
/// Child mode: the corpus entry a `fresh` child compiles and checks.
const CHILD_ENTRY: &str = "CK_SERVE_GATE_ENTRY";
/// Child mode: where a `fresh` child writes its baselines.
const CHILD_OUT: &str = "CK_SERVE_GATE_OUT";

/// This test's own name, for a child's `--exact` filter.
const TEST_NAME: &str = "a_served_transaction_answers_exactly_what_a_fresh_process_would";

/// How long the parent waits for the server child to bind. Generous: the child
/// pre-warms the stdlib (two front-end builds) before it accepts, and this runs
/// under a loaded `cargo test --workspace`.
const BIND_TIMEOUT: Duration = Duration::from_mins(2);

/// One fresh process's baselines for one corpus entry.
struct Fresh {
    entry: String,
    /// The objects at `BackendOpt::Speed` and `BackendOpt::None` — two compiles
    /// of the same entry, so the `--opt` word round-trip has something to be
    /// wrong about.
    ///
    /// `None` for [`TRAPPED`], which is a **deliberately un-compilable** corpus
    /// entry: its whole purpose is to raise the diagnostics the check legs need,
    /// and asking it for an object would only assert that a trapped app stays
    /// trapped — which its own `trap.md` already gates.
    objects: Option<(Vec<u8>, Vec<u8>)>,
    /// `ckc check <entry>` as text: `(stdout, stderr, clean)`, rendered **plain**
    /// — the style a piped caller asks for.
    check: (String, String, bool),
    /// `ckc check <entry> --traps` as text, plain.
    traps: (String, String, bool),
    /// The same check rendered **bold** — the style a caller on a terminal asks
    /// for. `None` for the entries [`styled`] excludes: ANSI marks land only on
    /// rendered diagnostics, so on a clean app the two styles agree and the leg
    /// would compare empty stderr against empty stderr.
    bold: Option<(String, String, bool)>,
}

impl Fresh {
    /// The `--opt speed` object, or a panic naming the entry that has none.
    fn speed(&self) -> &[u8] {
        &self
            .objects
            .as_ref()
            .unwrap_or_else(|| panic!("`{}` is a compiling baseline", self.entry))
            .0
    }

    /// The `--opt none` object.
    fn none(&self) -> &[u8] {
        &self
            .objects
            .as_ref()
            .unwrap_or_else(|| panic!("`{}` is a compiling baseline", self.entry))
            .1
    }
}

/// A transaction answered by the resident compiler must be **byte-identical** to
/// what a fresh process answers — objects and diagnostics alike, in any order,
/// at any point in the server's life.
#[test]
fn a_served_transaction_answers_exactly_what_a_fresh_process_would() {
    // Child modes first: the parent half below re-execs this binary, and would
    // otherwise recurse.
    if let Ok(role) = std::env::var(CHILD_ROLE) {
        run_child(&role);
        return;
    }

    // Stand the CLIENT in the repo root, and (below) the server at `/`.
    //
    // Without this the `cwd` leg is vacuous, and vacuous in a way that looks fine:
    // `cargo test` runs with the crate directory as cwd, the corpus is not beneath
    // it, so every diagnostic renders as an absolute path — and a server that
    // ignored the request's `cwd` entirely would agree with the baseline down to
    // the byte. From the repo root the corpus *is* beneath the cwd, so the one
    // path rule renders `tests/corpus/…`, which the server can only produce by
    // using the caller's cwd rather than its own. [`assert_probative`] checks the
    // baseline really did come out relative, so this cannot quietly revert.
    std::env::set_current_dir(repo_root()).expect("stand the client in the repo root");

    let scratch = unique_scratch_dir();
    std::fs::create_dir_all(&scratch).expect("create the gate's scratch dir");
    let guard = Teardown::new(scratch.clone());
    let stdlib = repo_root()
        .join("tests")
        .join("corpus")
        .join("stdlib")
        .canonicalize()
        .expect("canonicalize the corpus stdlib");

    // Every baseline comes from its OWN cold process: one compile, one check, a
    // memo that was never populated. That is what "fresh" has to mean here.
    let baselines: Vec<Fresh> = checked()
        .map(|entry| fresh_baseline(&scratch, entry, &stdlib))
        .collect();

    let socket = scratch.join("gate.sock");
    let mut server = Server(spawn_server(&socket, &stdlib));
    await_bind(&socket, &mut server.0);

    let answers = run_transactions(&socket);

    // The whole point is that ONE process answered all of the above. If it died
    // and something else answered, every comparison below is meaningless.
    assert!(
        server
            .0
            .try_wait()
            .expect("poll the server child")
            .is_none(),
        "the server child exited during the gate — the transactions above were not \
         all answered by one resident process, so nothing they agree about is \
         evidence of residency"
    );

    assert_probative(&baselines, &answers);
    assert_equivalent(&baselines, &answers);

    drop(server);
    drop(guard);
}

/// The server child, reaped on drop.
///
/// A guard rather than a `kill()` at the end of the test, because the assertions
/// above are *expected* to panic when something regresses — and a panic that also
/// leaks a long-lived compiler process would make the next run of the suite fail
/// for a second, unrelated reason.
struct Server(Child);

impl Drop for Server {
    fn drop(&mut self) {
        drop(self.0.kill());
        drop(self.0.wait());
    }
}

/// Everything the resident compiler answered, in the order it was asked.
struct Served {
    /// `(transaction index, entry, object)` for each of [`SERVED`], at `speed`.
    speed: Vec<(usize, &'static str, Vec<u8>)>,
    /// The one `--opt none` object, for `ENTRIES[0]`.
    none: Vec<u8>,
    /// `(entry, (stdout, stderr, clean))` for each checked entry, asked **plain**.
    checks: Vec<(&'static str, (String, String, bool))>,
    /// The same, with `--traps`.
    traps: Vec<(&'static str, (String, String, bool))>,
    /// The same again, asked **bold**, for the [`styled`] entries.
    bold: Vec<(&'static str, (String, String, bool))>,
}

/// Every entry the gate **checks** — the compiling ones plus the trapped one.
fn checked() -> impl Iterator<Item = &'static str> {
    ENTRIES.iter().copied().chain(std::iter::once(TRAPPED))
}

/// Every entry the gate additionally checks at `bold`. Only the trapped one:
/// style reaches the bytes solely through a *rendered diagnostic*, so asking a
/// clean app twice buys two identical answers and one more front-end build.
fn styled() -> impl Iterator<Item = &'static str> {
    std::iter::once(TRAPPED)
}

/// Run every transaction, in order, against the ONE server at `socket`.
fn run_transactions(socket: &Path) -> Served {
    Served {
        speed: SERVED
            .iter()
            .enumerate()
            .map(|(index, &entry)| {
                (
                    index,
                    entry,
                    served_object(socket, entry, BackendOpt::Speed),
                )
            })
            .collect(),
        none: served_object(socket, ENTRIES[0], BackendOpt::None),
        checks: checked()
            .map(|entry| (entry, served_check(socket, entry, false, false)))
            .collect(),
        traps: checked()
            .map(|entry| (entry, served_check(socket, entry, true, false)))
            .collect(),
        bold: styled()
            .map(|entry| (entry, served_check(socket, entry, false, true)))
            .collect(),
    }
}

/// **The property.** Every answer the server gave equals what a cold process
/// gives for the same question.
fn assert_equivalent(baselines: &[Fresh], answers: &Served) {
    for (index, entry, object) in &answers.speed {
        assert_bytes_match(
            &format!("transaction {index} (`{entry}`, --opt speed)"),
            object,
            baseline(baselines, entry).speed(),
        );
    }
    assert_bytes_match(
        &format!("the `--opt none` transaction (`{}`)", ENTRIES[0]),
        &answers.none,
        baseline(baselines, ENTRIES[0]).none(),
    );
    for (entry, text) in &answers.checks {
        assert_text_matches(entry, "check", text, &baseline(baselines, entry).check);
    }
    for (entry, text) in &answers.traps {
        assert_text_matches(
            entry,
            "check --traps",
            text,
            &baseline(baselines, entry).traps,
        );
    }
    for (entry, text) in &answers.bold {
        assert_text_matches(entry, "check (bold)", text, bold_baseline(baselines, entry));
    }
}

/// The fresh baseline for `entry`, or a panic naming it.
fn baseline<'a>(baselines: &'a [Fresh], entry: &str) -> &'a Fresh {
    baselines
        .iter()
        .find(|f| f.entry == entry)
        .unwrap_or_else(|| panic!("a fresh baseline exists for `{entry}`"))
}

/// The fresh **bold** baseline for `entry`, or a panic naming it.
fn bold_baseline<'a>(baselines: &'a [Fresh], entry: &str) -> &'a (String, String, bool) {
    baseline(baselines, entry)
        .bold
        .as_ref()
        .unwrap_or_else(|| panic!("`{entry}` is a styled baseline"))
}

/// **Before comparing anything, establish that comparing proves something.**
///
/// A byte-equality gate fails open in three ways, and each is checked here rather
/// than hoped for: empty artifacts (two of them compare equal), a compiler that
/// emits the same bytes for every project (then equality says nothing about
/// *which* project was compiled), and an `--opt` word that is ignored (then the
/// `none` leg is silently a second `speed` leg).
///
/// This is not hypothetical hygiene. An earlier reproducibility gate on this
/// project compared a file to itself for weeks — green, over a compiler that was
/// provably broken.
fn assert_probative(baselines: &[Fresh], answers: &Served) {
    let (served, none) = (&answers.speed, &answers.none);
    let compiling: Vec<&Fresh> = ENTRIES.iter().map(|e| baseline(baselines, e)).collect();
    for fresh in &compiling {
        assert!(
            !fresh.speed().is_empty() && !fresh.none().is_empty(),
            "the fresh baseline for `{}` is an EMPTY object — two empty artifacts \
             compare equal, so every comparison below would pass for the wrong reason",
            fresh.entry
        );
    }
    for (index, entry, object) in served {
        assert!(
            !object.is_empty(),
            "transaction {index} (`{entry}`) answered with an EMPTY object"
        );
    }
    assert!(
        !none.is_empty(),
        "the `--opt none` transaction answered with an EMPTY object"
    );
    let distinct: BTreeSet<&[u8]> = compiling.iter().map(|f| f.speed()).collect();
    assert_eq!(
        distinct.len(),
        compiling.len(),
        "{} corpus entries produced only {} distinct objects — this gate cannot \
         tell the entries apart, so byte-equality below would be satisfied by a \
         compiler that emits one artifact for everything",
        compiling.len(),
        distinct.len()
    );
    let head = baseline(baselines, ENTRIES[0]);
    assert_ne!(
        head.speed(),
        head.none(),
        "`{}` emitted identical objects at `--opt speed` and `--opt none`, so the \
         `--opt` round-trip leg proves nothing about whether the level crossed the \
         wire at all",
        head.entry
    );
    // One clean app and one that raises diagnostics: without both, "every check
    // answers with an empty stderr" would satisfy the check legs.
    let trapped = baseline(baselines, TRAPPED);
    assert!(
        !trapped.check.1.is_empty() && !trapped.check.2,
        "`{TRAPPED}` was supposed to raise diagnostics and checked CLEAN — the \
         check legs then compare only empty stderr against empty stderr"
    );
    assert!(
        baseline(baselines, ENTRIES[0]).check.2,
        "`{}` was supposed to check clean and did not — the check legs then never \
         exercise the clean answer",
        ENTRIES[0]
    );
    // The `cwd` leg only proves something if the baseline came out RELATIVE. A
    // baseline full of absolute paths is one a server that ignored the request's
    // `cwd` would reproduce exactly, and the leg would be decoration.
    let root = repo_root().display().to_string();
    assert!(
        trapped.check.1.contains("tests/corpus/") && !trapped.check.1.contains(&root),
        "`{TRAPPED}`'s fresh diagnostics render ABSOLUTE paths, so a server that \
         ignored the caller's cwd would match them byte for byte and the `cwd` leg \
         would prove nothing. The gate stands the client in `{root}` precisely so \
         the one path rule renders `tests/corpus/…`; that is what regressed.\n\
         What it rendered:\n{}",
        trapped.check.1
    );
    // …and the `bold` leg only proves something if the two styles render
    // DIFFERENTLY. If they ever agree, a request that dropped `bold` — or a
    // server that answered every caller at its own style — would satisfy both
    // legs, and the pair would be two spellings of one assertion.
    for entry in styled() {
        let (plain, bold) = (
            &baseline(baselines, entry).check.1,
            &bold_baseline(baselines, entry).1,
        );
        assert_ne!(
            plain, bold,
            "`{entry}` rendered IDENTICAL stderr at `plain` and at `bold`, so the \
             `bold` leg cannot tell a carried style from a dropped one. Style \
             reaches the bytes only through a rendered diagnostic; if this entry \
             stopped raising one, pick a `styled()` entry that does."
        );
        assert!(
            bold.contains('\u{1b}') && !plain.contains('\u{1b}'),
            "`{entry}`'s two styles differ, but not by ANSI marks — the leg is \
             then measuring something other than the style that crossed the wire"
        );
    }
}

/// Compare one served artifact against its fresh baseline, naming the suspects in
/// the order they are worth checking.
fn assert_bytes_match(what: &str, got: &[u8], want: &[u8]) {
    assert_eq!(
        got.len(),
        want.len(),
        "{what} came back {} bytes where a fresh process emits {} — a served \
         transaction is NOT substitutable for a local compile. Suspects, in order: \
         state carried from an earlier transaction on the same server (the stdlib \
         artifact is shared by `Arc` and its parsed closure cloned per transaction, \
         `matcher_eval::share`), then the artifact being truncated in transit \
         (`serve/wire.rs` framing), then the transaction reading a different \
         project than the request named. If `reproducible_emit` is ALSO red, fix \
         that first: this leg compares across processes and inherits its failure.",
        got.len(),
        want.len()
    );
    assert!(
        got == want,
        "{what} came back with DIFFERENT bytes than a fresh process emits (first \
         difference at offset {}) — a served transaction is NOT substitutable for a \
         local compile. Same suspects as above, and note the lengths MATCH, which \
         rules out truncation and points at carried state.",
        first_difference(got, want)
    );
}

/// Compare one served check's text against its fresh baseline, per stream.
fn assert_text_matches(
    entry: &str,
    what: &str,
    got: &(String, String, bool),
    want: &(String, String, bool),
) {
    assert_eq!(
        got.0, want.0,
        "`ckc {what} {entry}` answered with different STDOUT through the server \
         than a fresh process produces. The server renders with the CLIENT's cwd \
         and style (`serve/wire.rs` carries both); a request that stopped carrying \
         either would land exactly here."
    );
    assert_eq!(
        got.1, want.1,
        "`ckc {what} {entry}` answered with different STDERR through the server \
         than a fresh process produces. Two caller properties reach these bytes, \
         and each fails here in its own shape: a dropped `cwd` renders ABSOLUTE \
         paths (the one path rule prints a file relative to the caller's \
         directory, and the server's is not the caller's), while a dropped `bold` \
         renders the WRONG ANSI marks — `\\u{{1b}}[1m` where the caller asked for \
         plain, or plain where it asked for bold. Look at which of the two the \
         diff below actually is before reading `serve/wire.rs`."
    );
    assert_eq!(
        got.2, want.2,
        "`ckc {what} {entry}` disagreed with a fresh process about whether the app \
         is CLEAN — the exit code a caller adopts"
    );
}

/// Run one served `object` transaction, or fail with what the server said.
fn served_object(socket: &Path, entry: &str, opt: BackendOpt) -> Vec<u8> {
    let app = corpus_app(entry);
    let answer = ck_driver::serve::request_object(socket, &app, &stdlib_root(), opt)
        .unwrap_or_else(|e| panic!("the object transaction for `{entry}` did not complete: {e}"));
    assert_eq!(
        answer.code, 0,
        "the server refused to compile `{entry}`: {}",
        answer.stderr
    );
    answer.artifact
}

/// Run one served `check` transaction as `(stdout, stderr, clean)`, asked at the
/// given style. `bold` is passed rather than left to the client's own terminal so
/// this gate answers the same whether the suite runs on a tty or a pipe.
fn served_check(socket: &Path, entry: &str, traps: bool, bold: bool) -> (String, String, bool) {
    let app = corpus_app(entry);
    let answer = ck_driver::serve::request_check(socket, &app, &stdlib_root(), traps, bold)
        .unwrap_or_else(|e| panic!("the check transaction for `{entry}` did not complete: {e}"));
    (answer.stdout, answer.stderr, answer.code == 0)
}

/// Re-exec this binary as a cold process that compiles and checks `entry` once,
/// and read back what it produced.
fn fresh_baseline(scratch: &Path, entry: &str, stdlib: &Path) -> Fresh {
    let out = scratch.join(format!("fresh.{entry}"));
    std::fs::create_dir_all(&out).expect("create a baseline's output dir");
    let done = child_command()
        .env(CHILD_ROLE, "fresh")
        .env(CHILD_ENTRY, entry)
        .env(CHILD_OUT, &out)
        .env(CHILD_STDLIB, stdlib)
        // The baseline is the answer a user standing where the CLIENT stands
        // would get, so the cold process stands there too.
        .current_dir(repo_root())
        .output()
        .expect("re-exec this test binary as a fresh compiler");
    assert!(
        done.status.success(),
        "the fresh baseline for `{entry}` failed ({}); its output was:\n{}{}",
        done.status,
        String::from_utf8_lossy(&done.stdout),
        String::from_utf8_lossy(&done.stderr)
    );
    let text = |name: &str| -> (String, String, bool) {
        (
            read_string(&out.join(format!("{name}.out"))),
            read_string(&out.join(format!("{name}.err"))),
            read_string(&out.join(format!("{name}.clean"))) == "clean",
        )
    };
    Fresh {
        entry: entry.to_owned(),
        objects: compiles(entry).then(|| {
            (
                read_bytes(&out.join("speed.o")),
                read_bytes(&out.join("none.o")),
            )
        }),
        check: text("check"),
        traps: text("traps"),
        bold: styled().any(|e| e == entry).then(|| text("bold")),
    }
}

/// Whether this entry is one the gate asks for **objects**. [`TRAPPED`] is not:
/// it is a deliberately un-compilable corpus app, present only so the check legs
/// have real diagnostics to compare.
fn compiles(entry: &str) -> bool {
    entry != TRAPPED
}

/// The child half. `server` binds and serves; `fresh` produces one cold
/// process's baselines.
fn run_child(role: &str) {
    let stdlib = PathBuf::from(std::env::var(CHILD_STDLIB).expect("the child's stdlib root"));
    match role {
        "server" => {
            let socket = PathBuf::from(std::env::var(CHILD_SOCKET).expect("the child's socket"));
            // The real entry point, not a test-only stand-in: whatever `ckc serve`
            // does, this gate is measuring.
            let _ = ck_driver::serve::serve(Some(socket), Some(stdlib));
        }
        "fresh" => {
            let entry = std::env::var(CHILD_ENTRY).expect("the child's corpus entry");
            let out = PathBuf::from(std::env::var(CHILD_OUT).expect("the child's output dir"));
            let app = corpus_app(&entry);
            if compiles(&entry) {
                for (name, opt) in [("speed", BackendOpt::Speed), ("none", BackendOpt::None)] {
                    let object = ck_driver::compile::compile_project_object(&app, &stdlib, opt)
                        .unwrap_or_else(|e| panic!("fresh compile of `{entry}` at {name}: {e:?}"));
                    std::fs::write(out.join(format!("{name}.o")), &object)
                        .expect("write an object");
                }
            }
            // The SAME renderer the served transaction runs (`ck_driver::check`),
            // driven with this process's own cwd and an EXPLICIT style — which is
            // exactly what the client sends, so the two are comparable by
            // construction rather than by coincidence. Neither side samples a
            // terminal: this child's streams are piped by `.output()` and the
            // parent's may or may not be a tty, and a baseline whose bytes depend
            // on how the developer launched the suite is not a baseline.
            let cwd = std::env::current_dir().expect("a cwd");
            let mut legs = vec![("check", false, false), ("traps", true, false)];
            if styled().any(|e| e == entry) {
                legs.push(("bold", false, true));
            }
            for (name, traps, bold) in legs {
                let text = ck_driver::check::project_text(&app, &stdlib, traps, bold, &cwd);
                std::fs::write(out.join(format!("{name}.out")), &text.stdout)
                    .expect("write stdout");
                std::fs::write(out.join(format!("{name}.err")), &text.stderr)
                    .expect("write stderr");
                std::fs::write(
                    out.join(format!("{name}.clean")),
                    if text.clean { "clean" } else { "dirty" },
                )
                .expect("write the clean flag");
            }
        }
        other => panic!("unknown child role `{other}`"),
    }
}

/// Spawn the server child. Its streams are captured: a libtest binary prints a
/// summary, and the server narrates its own startup — neither belongs interleaved
/// into this run's output, and both are surfaced by [`await_bind`] when it fails,
/// where they are the whole diagnostic.
fn spawn_server(socket: &Path, stdlib: &Path) -> Child {
    child_command()
        .env(CHILD_ROLE, "server")
        .env(CHILD_SOCKET, socket)
        .env(CHILD_STDLIB, stdlib)
        // Deliberately NOT the client's directory. A daemon is started from
        // wherever the user happened to be, which is not where the caller of any
        // later transaction is standing — so the gate makes the two differ, and
        // the difference is what gives the `cwd` leg something to prove.
        .current_dir("/")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("re-exec this test binary as a resident compiler")
}

/// Wait until the server child is answering on `socket`.
///
/// Polls for a **connect**, not for the file: the socket appears before the
/// pre-warm finishes, and a gate that started sending then would be timing the
/// warm-up rather than the resident path. A child that dies first is reported
/// with its own output rather than as a timeout.
fn await_bind(socket: &Path, server: &mut Child) {
    let deadline = Instant::now() + BIND_TIMEOUT;
    loop {
        if std::os::unix::net::UnixStream::connect(socket).is_ok() {
            return;
        }
        if let Some(status) = server.try_wait().expect("poll the server child") {
            panic!(
                "the server child exited ({status}) before binding `{}`; its output was:\n{}{}",
                socket.display(),
                drain(server.stdout.as_mut()),
                drain(server.stderr.as_mut())
            );
        }
        assert!(
            Instant::now() < deadline,
            "the server child never answered on `{}` within {BIND_TIMEOUT:?}",
            socket.display()
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Read whatever a child has written to one of its pipes so far.
fn drain(pipe: Option<&mut impl Read>) -> String {
    let mut out = String::new();
    if let Some(pipe) = pipe {
        drop(pipe.read_to_string(&mut out));
    }
    out
}

/// This test binary, filtered to this one test — the shape both child roles are
/// launched with.
fn child_command() -> Command {
    let exe = std::env::current_exe().expect("this test binary's own path");
    let mut command = Command::new(exe);
    command.args(["--exact", TEST_NAME, "--test-threads", "1"]);
    command
}

/// The first offset at which two artifacts disagree.
fn first_difference(left: &[u8], right: &[u8]) -> usize {
    left.iter()
        .zip(right)
        .position(|(a, b)| a != b)
        .unwrap_or_else(|| left.len().min(right.len()))
}

/// Read one baseline file, failing with the path when it is missing.
fn read_bytes(path: &Path) -> Vec<u8> {
    std::fs::read(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

/// Read one baseline file as text.
fn read_string(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

/// Removes this run's scratch dir on drop.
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

/// A process-unique scratch dir so concurrent gates never contend. Short, because
/// a Unix socket path lives in it and `sun_path` is 108 bytes.
fn unique_scratch_dir() -> PathBuf {
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("cksv-{}-{seq}", std::process::id()))
}

/// The corpus app directory `<repo>/tests/corpus/<name>`, canonicalized.
/// Resolve the app by NAME across both corpus roots (`ck_cktest::corpus_app_dir`),
/// so moving an app between `tests/corpus/` and `tests/corpus_test_run/` does not
/// break this gate.
fn corpus_app(name: &str) -> PathBuf {
    ck_cktest::corpus_app_dir(&repo_root(), name)
        .canonicalize()
        .unwrap_or_else(|e| panic!("canonicalize the corpus app `{name}`: {e}"))
}

/// The corpus stdlib root, canonicalized.
fn stdlib_root() -> PathBuf {
    repo_root()
        .join("tests")
        .join("corpus")
        .join("stdlib")
        .canonicalize()
        .expect("canonicalize the corpus stdlib")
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
