//! The **resident-compilation equivalence gate** — the precondition for
//! `ckc serve`.
//!
//! A resident compiler is a long-lived process that runs one **compilation
//! transaction** per request. The property this gate pins is the one that makes
//! such a process shippable at all:
//!
//! > An artifact compiled by a resident (long-lived, already-used) process must
//! > be **byte-identical** to one compiled by a fresh process.
//!
//! The process is already stateful, before any server exists. `b412206` gave the
//! driver a per-process, content-keyed memo of the stdlib front-end artifact
//! (`ck_driver::matcher_eval`), whose admission rule is: **sight** the key on the
//! first compile, **store** the artifact on the second, **hand it back** from the
//! third on. So a process that compiles three projects has already taken the
//! resident path, and from transaction 2 onward the memo hands each transaction
//! an `Arc<MatcherHarness>` — and with it the `Interner` — that transaction 1
//! built. That is exactly the shape that hides "compile N passes, N+1 fails,
//! both pass alone".
//!
//! # What it catches
//!
//! Each of the three axes is a real, reachable defect, and each is covered by a
//! transaction position in the sequences below:
//!
//! 1. **State leaking from transaction N into N+1** — symbol interning is the
//!    known suspect: compiling mints symbols, and a memo hit re-hands a used
//!    `Interner`. Covered by every non-first transaction in a resident sequence.
//! 2. **Order dependence** — `A`-then-`B` differing from `B`-then-`A`. Covered by
//!    [`RESIDENT_FWD`] and [`RESIDENT_REV`], which visit the same three entries
//!    in opposite orders.
//! 3. **A memo hit emitting different bytes than a memo miss.** Covered because
//!    the fresh baselines are single-compile processes (always a miss) while
//!    transactions at index >= 2 of a resident sequence are always hits — and
//!    `counter` / `records_04` appear in a resident sequence on *both* sides of
//!    that line.
//!
//! # Why in-process double compilation is legitimate HERE
//!
//! Its sibling gate, `reproducible_emit.rs`, refuses to double-compile in one
//! process, and says why: one process shares one `RandomState` seed, so a
//! hash-order leak would reproduce identically in both compiles and the gate
//! would pass while the compiler stayed irreproducible. The symmetric question
//! for this gate is "then why is comparing two in-process compiles honest here?",
//! and the answer is that the two gates own different axes:
//!
//! * `reproducible_emit` **varies the process and holds the transaction index
//!   fixed** (two processes, one compile each). It owns process entropy.
//! * This gate **varies the transaction index**. Its
//!   [same-process leg][`RESIDENT_FWD`] holds the process — and therefore the
//!   seed — *fixed*, which is not a blind spot but the control: a difference
//!   between transaction 0 and transaction 3 of ONE process cannot be blamed on
//!   process entropy, so it is necessarily carried state.
//!
//! The cross-process leg (every resident transaction against a fresh baseline)
//! is still needed on top of that, because a leak can be self-consistent within
//! a process — a memo hit that emits different-but-stable bytes for *every*
//! transaction would be invisible to the same-process leg alone.
//!
//! `reproducible_emit` is this gate's **precondition**: byte-comparison across
//! processes is only meaningful once emission is deterministic (`a224d90`). If
//! both gates are red, fix reproducibility first — the cross-process leg here
//! inherits that failure. If only this one is red, the defect is residency, and
//! the same-process assertion says so unambiguously.
//!
//! # Why these corpus entries
//!
//! All three are drawn from the 45 corpus entries that emitted differently on
//! every run before `a224d90`. That is the point of the pick, not a coincidence:
//! an entry whose emission was *insensitive* to a perturbation of emission order
//! is a poor detector of any other perturbation. These three demonstrably move
//! when the compiler's internal ordering moves. They also cover distinct shapes,
//! so a regression says which — the shapes as `reproducible_emit` characterizes
//! them: `counter` (actors + compile-time dispatch), `records_04` (a whole record
//! crossing the actor boundary both ways) and `tensor_backprop` (a large
//! multi-module tensor closure).
//!
//! # Scope
//!
//! Objects only, not linked ELFs. `compile_project_object` **is** the resident
//! surface — the bytes a `ckc serve` transaction would return — whereas the
//! linker is a fresh subprocess on every call and carries no in-process state, so
//! linking here would double the cost for no residency signal.
//! `reproducible_emit` covers the linked half.
//!
//! Cost: 5 child processes, 11 compiles, no container.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

/// The single-transaction sequences that establish the **fresh** baseline for
/// each entry: a cold process, one compile, always a memo miss.
const FRESH: &[(&str, &str)] = &[
    ("fresh_counter", "counter"),
    ("fresh_records", "records_04"),
    ("fresh_tensor", "tensor_backprop"),
];

/// The forward resident sequence. Five transactions in one process, chosen so
/// every axis has a witness: `counter` is compiled at index 0 (a memo miss, the
/// key's first sighting) **and** at index 3 (a memo hit, after two other projects
/// have run through the process); `records_04` likewise at 1 and 4.
const RESIDENT_FWD: &[&str] = &[
    "counter",
    "records_04",
    "tensor_backprop",
    "counter",
    "records_04",
];

/// The reverse resident sequence — the order-dependence axis. The same three
/// entries in the opposite order, so `tensor_backprop` is compiled first here and
/// third in [`RESIDENT_FWD`], and `counter` third here and first there.
const RESIDENT_REV: &[&str] = &["tensor_backprop", "records_04", "counter"];

/// The resident sequences, by tag.
const RESIDENT: &[(&str, &[&str])] = &[
    ("resident_fwd", RESIDENT_FWD),
    ("resident_rev", RESIDENT_REV),
];

/// Set on the re-exec'd child: the comma-separated corpus entries it compiles,
/// in order, in ONE process.
const CHILD_SEQ: &str = "CK_RESIDENT_CHILD_SEQ";

/// Set on the re-exec'd child: the directory it writes one object per
/// transaction into.
const CHILD_OUT: &str = "CK_RESIDENT_CHILD_OUT";

/// This test's own name, for the child's `--exact` filter.
const TEST_NAME: &str = "a_resident_process_emits_the_same_bytes_as_a_fresh_one";

/// One completed compilation transaction: which entry it compiled, at which
/// index in its process's sequence, and where its object landed.
struct Transaction {
    entry: &'static str,
    index: usize,
    object: PathBuf,
}

/// Compiling a project in a process that has already compiled others must emit
/// exactly the bytes a cold process emits — in any order, on a memo hit or a
/// memo miss.
#[test]
fn a_resident_process_emits_the_same_bytes_as_a_fresh_one() {
    // Child mode: run one sequence and return. Must stay first — the parent half
    // below would otherwise re-exec forever.
    if let Ok(seq) = std::env::var(CHILD_SEQ) {
        compile_sequence(&seq);
        return;
    }

    let scratch = unique_scratch_dir();
    std::fs::create_dir_all(&scratch).expect("create the gate's scratch dir");
    let guard = Teardown::new(scratch.clone());

    let fresh: Vec<(&str, Vec<Transaction>)> = FRESH
        .iter()
        .map(|&(tag, entry)| (tag, spawn_sequence(&scratch, tag, &[entry])))
        .collect();
    let resident: Vec<(&str, Vec<Transaction>)> = RESIDENT
        .iter()
        .map(|&(tag, seq)| (tag, spawn_sequence(&scratch, tag, seq)))
        .collect();

    let all: Vec<&Transaction> = fresh
        .iter()
        .chain(&resident)
        .flat_map(|(_, txns)| txns.iter())
        .collect();
    assert_distinct_non_empty(&all);

    // Every fresh run is one transaction, so its object IS the baseline.
    let baselines: Vec<(&str, Vec<u8>)> = fresh
        .iter()
        .map(|(tag, txns)| {
            let [txn] = &txns[..] else {
                panic!("`{tag}` is a single-transaction baseline run");
            };
            (txn.entry, read(&txn.object))
        })
        .collect();
    for (tag, txns) in &resident {
        assert_matches_fresh(tag, txns, &baselines);
        assert_stable_within_process(tag, txns);
    }

    drop(guard);
}

/// The **cross-process leg**: every transaction of a resident process must equal
/// the cold process's bytes for that entry. This is what "a resident compiler is
/// substitutable for a fresh one" means, and it is the leg that catches a leak
/// which is self-consistent within a process.
fn assert_matches_fresh(tag: &str, txns: &[Transaction], baselines: &[(&str, Vec<u8>)]) {
    for txn in txns {
        let got = read(&txn.object);
        let want: &[u8] = &baselines
            .iter()
            .find(|(name, _)| *name == txn.entry)
            .unwrap_or_else(|| panic!("a fresh baseline exists for `{}`", txn.entry))
            .1;
        let (entry, index) = (txn.entry, txn.index);
        assert_eq!(
            got.len(),
            want.len(),
            "`{tag}` transaction {index} (`{entry}`) emitted an object of a different length \
             than a fresh process did ({} resident vs {} fresh) — a resident compiler is NOT \
             substitutable for a fresh one. Suspects, in order: state carried from an earlier \
             transaction (symbol interning — from transaction 2 on, a stdlib memo hit re-hands \
             the `Interner` that transaction 1 built, see `matcher_eval.rs`), then a memo hit \
             diverging from a memo miss. If `reproducible_emit` is ALSO red, fix that first: this leg compares across \
             processes and inherits its failure.",
            got.len(),
            want.len()
        );
        assert!(
            got == want,
            "`{tag}` transaction {index} (`{entry}`) emitted DIFFERENT object bytes than a fresh \
             process did (first difference at offset {}) — a resident compiler is NOT \
             substitutable for a fresh one. Suspects, in order: state carried from an earlier \
             transaction (symbol interning — from transaction 2 on, a stdlib memo hit re-hands \
             the `Interner` that transaction 1 built, see `matcher_eval.rs`), then a memo hit \
             diverging from a memo miss. If `reproducible_emit` is ALSO red, fix that first: this leg compares across \
             processes and inherits its failure.",
            first_difference(&got, want)
        );
    }
}

/// The **same-process leg**: two transactions of ONE process that compiled the
/// same entry must agree. The process — and therefore the `RandomState` seed — is
/// held fixed, so a failure here cannot be process entropy and is unambiguously
/// state carried from transaction to transaction. It is the leg that stays
/// meaningful even while `reproducible_emit` is red.
fn assert_stable_within_process(tag: &str, txns: &[Transaction]) {
    for (i, later) in txns.iter().enumerate() {
        let Some(first) = txns[..i].iter().find(|t| t.entry == later.entry) else {
            continue;
        };
        let (before, after) = (read(&first.object), read(&later.object));
        let (entry, a, b) = (later.entry, first.index, later.index);
        assert!(
            before == after,
            "`{tag}`: ONE process compiled `{entry}` at transaction {a} and again at \
             transaction {b}, and the two emissions DIFFER (first difference at offset {}). \
             Both ran under the same `RandomState` seed, so this cannot be process entropy — \
             it is state carried out of transactions {a}..{b} into the compiler. Symbol \
             interning is the first suspect: from transaction 2 on, a stdlib memo hit re-hands \
             the `Interner` that transaction 1 built (`matcher_eval.rs`).",
            first_difference(&before, &after)
        );
    }
}

/// The anti-fake-gate check, run before a single byte is compared: every object
/// this gate is about to diff must be a **distinct, non-empty** file.
///
/// This is not hypothetical hygiene. An earlier reproducibility gate on this
/// project built its two run paths with `Path::with_extension`, which *replaced*
/// the `.a` / `.b` run marker instead of appending to it, collapsed both runs
/// onto one path, and so compared a file to itself — passing green on a compiler
/// that was provably broken. A gate that cannot fail is worse than no gate.
fn assert_distinct_non_empty(all: &[&Transaction]) {
    let paths: BTreeSet<&Path> = all.iter().map(|t| t.object.as_path()).collect();
    assert_eq!(
        paths.len(),
        all.len(),
        "this gate would compare a file to ITSELF: {} transactions resolved to only {} distinct \
         paths. Every comparison downstream would pass unconditionally.",
        all.len(),
        paths.len()
    );
    for txn in all {
        let bytes = read(&txn.object);
        assert!(
            !bytes.is_empty(),
            "`{}` transaction {} emitted an EMPTY object — two empty artifacts compare equal, so \
             this gate would pass for the wrong reason.",
            txn.entry,
            txn.index
        );
    }
}

/// The child half: compile every entry of `seq` in THIS one process, in order,
/// writing each transaction's object bytes to its own file. No re-entry, no
/// process reset — this IS the resident process the gate is about.
fn compile_sequence(seq: &str) {
    let out = PathBuf::from(std::env::var(CHILD_OUT).expect("the child's output dir"));
    let stdlib = repo_root()
        .join("tests")
        .join("corpus")
        .join("stdlib")
        .canonicalize()
        .expect("canonicalize the corpus stdlib");

    for (index, entry) in seq.split(',').enumerate() {
        let app = corpus_app(entry)
            .canonicalize()
            .unwrap_or_else(|e| panic!("canonicalize the corpus app `{entry}`: {e}"));
        // `BackendOpt::default()` is `Speed`, the level the `run` / `disassemble`
        // paths compile at — so this gate covers the emission the owner ships,
        // and matches `reproducible_emit`'s.
        let opt = ck_driver::compile::BackendOpt::default();
        let object = ck_driver::compile::compile_project_object(&app, &stdlib, opt)
            .unwrap_or_else(|e| panic!("compile {} (transaction {index}): {e:?}", app.display()));
        std::fs::write(out.join(object_name(index, entry)), &object)
            .expect("write a transaction's object");
    }
}

/// `<index>.<entry>.o` — an unambiguous, per-transaction file name built by
/// composition, never by `Path::with_extension` (see [`assert_distinct_non_empty`]
/// for why that distinction is load-bearing).
fn object_name(index: usize, entry: &str) -> String {
    format!("{index}.{entry}.o")
}

/// Re-exec this test binary in child mode, handing it `seq` to compile in one
/// process, and return the transactions it produced. A separate process per
/// sequence is the whole point: the memo, the interner and every other
/// process-global start empty for each.
fn spawn_sequence(scratch: &Path, tag: &'static str, seq: &[&'static str]) -> Vec<Transaction> {
    let out = scratch.join(tag);
    std::fs::create_dir_all(&out).expect("create a sequence's output dir");
    let exe = std::env::current_exe().expect("this test binary's own path");
    // Captured, not inherited: the child is a libtest binary of its own and its
    // summary would otherwise interleave into this run's output. Surfaced only
    // when the child fails, where it is the whole diagnostic.
    let done = Command::new(exe)
        .args(["--exact", TEST_NAME, "--test-threads", "1"])
        .env(CHILD_SEQ, seq.join(","))
        .env(CHILD_OUT, &out)
        .output()
        .expect("re-exec this test binary in child mode");
    assert!(
        done.status.success(),
        "the child compile of `{tag}` ({seq:?}) failed ({}); its output was:\n{}{}",
        done.status,
        String::from_utf8_lossy(&done.stdout),
        String::from_utf8_lossy(&done.stderr)
    );
    seq.iter()
        .enumerate()
        .map(|(index, &entry)| Transaction {
            entry,
            index,
            object: out.join(object_name(index, entry)),
        })
        .collect()
}

/// Read one emitted object, failing with the path when it is missing.
fn read(path: &Path) -> Vec<u8> {
    std::fs::read(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

/// The first offset at which two objects disagree — the assertion message's
/// pointer at where emission diverged.
fn first_difference(left: &[u8], right: &[u8]) -> usize {
    left.iter()
        .zip(right)
        .position(|(a, b)| a != b)
        .unwrap_or_else(|| left.len().min(right.len()))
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

/// A process-unique scratch dir so concurrent gates never contend.
fn unique_scratch_dir() -> PathBuf {
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("ck-resident-{}-{seq}", std::process::id()))
}

/// The corpus app directory `<repo>/tests/corpus/<name>`.
/// Resolve the app by NAME across both corpus roots (`ck_cktest::corpus_app_dir`),
/// so moving an app between `tests/corpus/` and `tests/corpus_test_run/` does not
/// break this gate.
fn corpus_app(name: &str) -> PathBuf {
    ck_cktest::corpus_app_dir(&repo_root(), name)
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
