//! The **MA3c-1** gate (`plan.md` row 14c): declared `receive<T>` slots
//! COMPILE — each body a hoisted handler fn under the two-word
//! `(state_region, msg_word)` ABI, the actor a tag → handler dispatch table,
//! and a dispatch CARRIES THE MESSAGE WORD to the handler's binder.
//!
//! No kernel exists to dispatch yet (MA3c-2), so this is a **synthetic
//! driver-level gate** (the LC7 `call_indirect_run.rs` precedent — but where
//! LC7 constructed both bodies by hand, this gate compiles the REAL
//! `tests/corpus/receive_dispatch` app through the real front-end + hoisting
//! path via [`ck_driver::compile::compile_receive_probe`]): the probe's
//! entry `CallIndirect`s each table entry's handler with a distinct message
//! word and exits with the sum of the returned words.
//!
//! **Exit == 42** proves, exact-value: (a) each tag routes to the RIGHT
//! handler — the two handlers transform their words differently (`Int`:
//! 19 → 21; `Cmd`: tag 1 → the `Snd` arm's 21, where swapped handlers give
//! 1 → 3 and 19 → no arm), so a wrong pairing cannot reproduce the sum; and
//! (b) each binder received the WORD, not garbage — both answers are
//! word-dependent. The freestanding "Done when" properties mirror LC7:
//! empty NEEDED, empty `nm -u`, no libc/`ck_rt` symbols, low KB (size
//! reported). Docker + host binutils are hard requirements, so this is not
//! `#[ignore]`d; a process-unique work name plus a `Drop` guard keep it
//! parallel-safe and leak-free.
//!
//! The compile-only companions pin the slice's honest scope-outs live on the
//! REAL `compile_project_object` run path (the `send_pending_run.rs`
//! precedent, minus the container — these stop at compile time): `sender` in
//! a receive body (MA3c-3's send slice), a message type that cannot ride one
//! mailbox word (MA4's codec), and an actor-CONST read (the actor items
//! REMAINING after MA3c-2a made `state` fields real — see
//! `actor_state_run.rs`) — each a real spanned `LowerError`, never a guess. The stone
//! itself also compiles through the ordinary run path, proving the hoisted
//! handlers ride `ckc run`'s emitted user-fn set.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};

use ck_driver::compile::{compile_project_object, compile_receive_probe};
use ck_driver::container;
use ck_driver::link::{find_crt, link_executable_freestanding_at};
use ck_driver::run::{work_dir_for, work_root};

/// `receive<Int>` gets 19 (→ 21) and `receive<Cmd>` gets `Snd`'s tag word 1
/// (→ the arm's 21): 21 + 21 — any misrouting or binder garbage misses it.
const EXPECTED_EXIT: i32 = 42;

/// The message words, in tag order (see [`EXPECTED_EXIT`]).
const MESSAGE_WORDS: &[i64] = &[19, 1];

/// The whole MA3c-1 proof: compile the real stone's receive slots through
/// the probe, assert the dispatch table's shape, run the linked binary in
/// the container (exit 42), and hold the freestanding ELF properties.
#[test]
fn dispatch_routes_each_message_word_to_its_declared_handler_freestanding() {
    build_toolchain();
    let name = unique_name("ck-receive-dispatch");
    let guard = Teardown::new(&name);

    let probe = compile_receive_probe(
        &corpus_app("receive_dispatch"),
        &corpus_stdlib(),
        MESSAGE_WORDS,
    )
    .expect("the receive_dispatch stone compiles through the probe");

    // The dispatch table: two entries, dense declaration-order tags, the
    // declared message types, DISTINCT handlers, both word-returning.
    assert_eq!(probe.table.len(), 2, "two receive slots ⇒ two table rows");
    assert_eq!(probe.table[0].tag, 0, "tags are declaration-dense from 0");
    assert_eq!(probe.table[1].tag, 1, "tags are declaration-dense from 0");
    assert_eq!(
        probe.table[0].message, "i64",
        "tag 0 is the declared `receive<Int>` — `Int` is the transparent \
         `i64` alias (slice_primitives), so the table renders the leaf"
    );
    assert!(
        probe.table[1].message.contains("Cmd"),
        "tag 1 is the declared `receive<Cmd>`; the table rendered {:?}",
        probe.table[1].message
    );
    assert_ne!(
        probe.table[0].handler, probe.table[1].handler,
        "each slot hoists its OWN handler fn"
    );
    assert!(
        probe.table.iter().all(|e| e.returns_word),
        "the stone's handlers declare `-> Int` (the gate's observation channel)"
    );

    // Link the probe object with the crt (the LC7 chain) and run it in the
    // shared container: the exit code is the sum of the handlers' answers.
    let binary = link_probe(&name, &probe.object);
    container::ensure(container::TEST_CONTAINER, &work_root()).expect("container up");
    let exit = container::exec(container::TEST_CONTAINER, &name, "receive_dispatch")
        .expect("docker exec the linked binary");
    assert_eq!(
        exit, EXPECTED_EXIT,
        "each message word must reach its declared handler's binder \
         (19 → 21 through `receive<Int>`, tag word 1 → 21 through `receive<Cmd>`)"
    );

    assert_freestanding_elf(&binary);

    drop(guard);
}

/// "A declared `receive<T>` slot compiles" is a property of the ordinary run
/// path too: `compile_project_object` on the stone hoists + emits both
/// handlers beside the (empty) spawn behavior — no probe involved.
#[test]
fn the_stone_compiles_through_the_ordinary_run_path() {
    let object = compile_project_object(
        &corpus_app("receive_dispatch"),
        &corpus_stdlib(),
        ck_codegen::BackendOpt::default(),
    )
    .expect("the receive_dispatch stone compiles on the `ckc run` path");
    assert!(!object.is_empty(), "the emitted object has bytes");
}

/// `sender` in a receive body = the honest `LowerError::ReceiveSender`,
/// naming MA3c-3's send-lowering slice — live on the real run path.
#[test]
fn a_receive_body_replying_through_sender_reports_the_honest_lowering_error() {
    let err = compile_project_object(
        &fixture("sender_pending"),
        &corpus_stdlib(),
        ck_codegen::BackendOpt::default(),
    )
    .expect_err("a reply cannot lower before MA3c-3");
    let msg = err.to_string();
    assert!(
        msg.contains("`sender`") && msg.contains("does not lower yet"),
        "the error names the sender scope-out; was:\n{msg}"
    );
    assert!(
        msg.contains("MA3c-3"),
        "the error names MA3c-3 (send lowering) as the closing slice; was:\n{msg}"
    );
}

/// A `receive<T>` whose T cannot ride ONE mailbox word = the honest
/// `LowerError::ReceiveMessage`, naming MA4's codec — live on the run path.
#[test]
fn a_wide_receive_message_reports_the_honest_codec_error() {
    let err = compile_project_object(
        &fixture("wide_message"),
        &corpus_stdlib(),
        ck_codegen::BackendOpt::default(),
    )
    .expect_err("a String message cannot ride one mailbox word before MA4");
    let msg = err.to_string();
    assert!(
        msg.contains("does not ride one") && msg.contains("mailbox word"),
        "the error states the one-word bootstrap; was:\n{msg}"
    );
    assert!(
        msg.contains("MA4"),
        "the error names MA4's message codec as the closing slice; was:\n{msg}"
    );
}

/// An actor-CONST read in a receive body = the honest
/// `LowerError::ReceiveState` (narrowed at MA3c-2a: `state` fields lower
/// now — `actor_state_run.rs` proves them — but the remaining actor items,
/// consts and helper fns, still do not) — live on the run path.
#[test]
fn a_receive_body_reading_an_actor_const_reports_the_honest_item_error() {
    let err = compile_project_object(
        &fixture("const_read"),
        &corpus_stdlib(),
        ck_codegen::BackendOpt::default(),
    )
    .expect_err("an actor const cannot lower in a receive body yet");
    let msg = err.to_string();
    assert!(
        msg.contains("actor-item reference") && msg.contains("does not lower"),
        "the error names the actor-item scope-out; was:\n{msg}"
    );
    assert!(
        msg.contains("`state` fields lower since MA3c-2a"),
        "the error records that state itself lowers now; was:\n{msg}"
    );
}

// -- harness -----------------------------------------------------------------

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

/// The corpus app directory `<repo>/tests/corpus/<name>`.
fn corpus_app(name: &str) -> PathBuf {
    repo_root().join("tests").join("corpus").join(name)
}

/// The live freestanding stdlib every gate compiles against.
fn corpus_stdlib() -> PathBuf {
    corpus_app("stdlib")
}

/// A `tests/fixtures/receive/<name>` error-fixture project.
fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("receive")
        .join(name)
}

/// Write the probe object into the per-run work dir and link it against the
/// crt into the freestanding binary (the LC7 chain).
fn link_probe(name: &str, object: &[u8]) -> PathBuf {
    let crt = find_crt().expect("ck_start.o next to the test executable (build ck_driver)");
    let out_dir = work_dir_for(name);
    std::fs::create_dir_all(&out_dir).expect("create the per-run work dir");
    link_executable_freestanding_at(object, &crt, &out_dir, "receive_dispatch")
        .expect("freestanding link")
}

/// The freestanding acceptance properties (`docs/stdlib.md` §7), asserted over
/// the linked binary: empty NEEDED, no undefined symbols, no libc/`ck_rt`
/// symbols, low KB — two handlers and an indirect-call entry are
/// instructions, not a runtime. The measured size is printed for the record.
fn assert_freestanding_elf(binary: &Path) {
    let dynamic = readelf_d(binary);
    assert!(
        !dynamic.contains("NEEDED"),
        "a freestanding static ELF must have no `NEEDED` entries; `readelf -d` was:\n{dynamic}"
    );
    let undefined = nm_undefined(binary);
    assert!(
        undefined.trim().is_empty(),
        "a freestanding binary must have no undefined symbols; `nm -u` was:\n{undefined}"
    );
    let symbols = nm_all(binary);
    for forbidden in ["ck_rt", "printf", "malloc", "__libc"] {
        assert!(
            !symbols.contains(forbidden),
            "a freestanding binary must reference no `{forbidden}` symbol; `nm` contained it"
        );
    }
    let size = std::fs::metadata(binary).expect("binary metadata").len();
    println!("receive_dispatch probe binary: {size} bytes");
    assert!(
        size < 100 * 1024,
        "a freestanding dispatch-probe binary should be low KB, was {size} bytes"
    );
}

/// `readelf -d <binary>` output (the dynamic section; empty NEEDED is the FS
/// property). Requires host binutils.
fn readelf_d(binary: &Path) -> String {
    let out = Command::new("readelf")
        .arg("-d")
        .arg(binary)
        .output()
        .expect("spawn `readelf`");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// `nm -u <binary>` output (undefined symbols; empty is the FS property).
fn nm_undefined(binary: &Path) -> String {
    let out = Command::new("nm")
        .arg("-u")
        .arg(binary)
        .output()
        .expect("spawn `nm -u`");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// `nm <binary>` output (all symbols; scanned for forbidden libc/`ck_rt` names).
fn nm_all(binary: &Path) -> String {
    let out = Command::new("nm").arg(binary).output().expect("spawn `nm`");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Removes this run's work subdir on drop. The shared container persists
/// across gates (many share it), so teardown only reclaims this run's state.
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
        let _ = std::fs::remove_dir_all(work_dir_for(&self.name));
    }
}

/// A process-unique work name so concurrent tests never contend.
fn unique_name(prefix: &str) -> String {
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}-{}-{seq}", std::process::id())
}

/// Build (once) the crt object + floor library the freestanding link needs —
/// `ck_driver`'s build script assembles `ck_start.o` into the profile target
/// dir; building `ckc` guarantees it is present next to the test executable.
fn build_toolchain() {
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
}
