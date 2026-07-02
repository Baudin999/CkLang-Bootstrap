//! The **FS6** headline gate (`stdlib.md` §8, plan.md §3 row 9): a freestanding
//! program emits a **host-readable meta record** whose wire framing is genuinely
//! CkLang.
//!
//! `tests/corpus/freestanding_crash_meta`'s `fn main` calls the CkLang meta
//! floor `Meta::crashed(7)` — the bootstrap per-event emit fn. It `openat`s the
//! run's `meta.stream` and frames one `ActorCrashed` record (wire tag 10) into
//! an `mmap`'d region with `Memory::store` word writes, then `Sys::write_bytes`
//! appends its 37 bytes. Before FS6 the wire codec was `ck_rt::wire::frame` in
//! Rust; now it is lowered CkLang (`Meta.ck`), linked into a freestanding binary
//! whose only asm is the `ck_syscall` trampoline.
//!
//! The host decodes the stream with the SAME unchanged reader
//! ([`ck_driver::meta`] / [`ck_rt::wire`]) and asserts the `ActorCrashed`
//! fields — bit compatibility with the Rust writer is the contract. It also
//! asserts the freestanding ELF properties (empty `NEEDED`, empty `nm -u`, no
//! libc/`ck_rt` symbols, low KB), matching `freestanding_concat_run.rs`.
//!
//! Docker + host binutils (`readelf`, `nm`) are hard requirements, so this is
//! not `#[ignore]`d; a process-unique work dir plus a `Drop` guard keep it
//! parallel-safe and leak-free.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use ck_rt::MetaEvent;

use ck_driver::meta::{META_STREAM_FILE, StreamReader};
use ck_driver::run::work_dir_for;

/// The actor id the corpus `fn main` emits (`Meta::crashed(7)`).
const CRASH_ACTOR: u32 = 7;

/// A freestanding `fn main` emits a host-readable `ActorCrashed` meta record via
/// the CkLang `Meta.ck` floor, and the linked binary is freestanding.
#[test]
fn fn_main_emits_a_host_readable_meta_record_freestanding() {
    let name = unique_name("ck-crash-meta");
    let guard = Teardown::new(&name);
    let app = corpus_app("freestanding_crash_meta");

    let exit = run_ck(&name, &app);
    assert_eq!(
        exit, 0,
        "the meta-emit binary should compile, link, and exit 0"
    );

    // Host-decode the stream with the UNCHANGED reader and assert the fields.
    let events = read_meta_stream(&work_dir_for(&name).join(META_STREAM_FILE));
    assert_eq!(
        events.len(),
        1,
        "exactly one `ActorCrashed` record should stream; got {events:#?}"
    );
    let MetaEvent::ActorCrashed {
        actor,
        error,
        hint,
        site,
    } = &events[0]
    else {
        panic!(
            "the record must decode as ActorCrashed, got {:?}",
            events[0]
        );
    };
    assert_eq!(actor.0, CRASH_ACTOR, "the emitted actor id round-trips");
    // The bootstrap ships empty strings (the runtime String copy is FS6 residue).
    assert_eq!(error, "", "error is the bootstrap's empty string");
    assert_eq!(hint, "", "hint is the bootstrap's empty string");
    // The synthetic raise-site span the floor wrote (`{file:0, start:1, end:2}`).
    assert_eq!(site.start.0, 1, "site.start round-trips");
    assert_eq!(site.end.0, 2, "site.end round-trips");

    // The linked binary lands in the container bind-mount, named after the app dir.
    let binary = work_dir_for(&name).join("freestanding_crash_meta");
    assert!(
        binary.is_file(),
        "the linked freestanding binary should exist at {}",
        binary.display()
    );

    // Empty NEEDED — no dynamic dependency.
    let dynamic = readelf_d(&binary);
    assert!(
        !dynamic.contains("NEEDED"),
        "a freestanding static ELF must have no `NEEDED` entries; `readelf -d` was:\n{dynamic}"
    );
    // No undefined symbols — every reference (incl. `ck_syscall`) is resolved.
    let undefined = nm_undefined(&binary);
    assert!(
        undefined.trim().is_empty(),
        "a freestanding binary must have no undefined symbols; `nm -u` was:\n{undefined}"
    );
    // No libc / `ck_rt` symbols — the wire codec is the lowered CkLang `Meta.ck`.
    let symbols = nm_all(&binary);
    for forbidden in ["ck_rt", "printf", "malloc", "__libc"] {
        assert!(
            !symbols.contains(forbidden),
            "a freestanding binary must reference no `{forbidden}` symbol; `nm` contained it"
        );
    }
    // Low KB — nothing like the ~2.1 MB libc floor.
    let size = std::fs::metadata(&binary).expect("binary metadata").len();
    assert!(
        size < 100 * 1024,
        "a freestanding meta-emit binary should be low KB, was {size} bytes"
    );

    drop(guard);
}

// -- harness -----------------------------------------------------------------

/// Poll the bind-mounted stream until the record decodes (or a generous deadline
/// elapses, returning what streamed so the `len` assert fails honestly).
fn read_meta_stream(path: &Path) -> Vec<MetaEvent> {
    let mut reader = StreamReader::new(path);
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut events = Vec::new();
    loop {
        events.extend(reader.poll());
        if !events.is_empty() || Instant::now() >= deadline {
            return events;
        }
        thread::sleep(Duration::from_millis(20));
    }
}

/// `ckc --container <name> run <app> --stdlib <repo>/tests/corpus/stdlib` (the
/// LIVE freestanding stdlib, which ships `Meta.ck`), returning the exit code.
fn run_ck(name: &str, app: &Path) -> i32 {
    let stdlib = repo_root().join("tests").join("corpus").join("stdlib");
    let status = Command::new(ck_binary())
        .args([
            "--container",
            ck_driver::container::TEST_CONTAINER,
            "--work",
            name,
            "run",
        ])
        .arg(app)
        .arg("--stdlib")
        .arg(&stdlib)
        .status()
        .expect("spawn the `ckc` binary");
    status.code().expect("`ck` exited with a status code")
}

fn readelf_d(binary: &Path) -> String {
    let out = Command::new("readelf")
        .arg("-d")
        .arg(binary)
        .output()
        .expect("spawn `readelf`");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn nm_undefined(binary: &Path) -> String {
    let out = Command::new("nm")
        .arg("-u")
        .arg(binary)
        .output()
        .expect("spawn `nm -u`");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn nm_all(binary: &Path) -> String {
    let out = Command::new("nm").arg(binary).output().expect("spawn `nm`");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Removes this run's work subdir on drop. The shared container persists across
/// gates, so teardown only reclaims this run's per-run state.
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

fn unique_name(prefix: &str) -> String {
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}-{}-{seq}", std::process::id())
}

fn corpus_app(name: &str) -> PathBuf {
    repo_root().join("tests").join("corpus").join(name)
}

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

fn ck_binary() -> PathBuf {
    static BUILD: Once = Once::new();
    BUILD.call_once(|| {
        let workspace = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .expect("workspace root from ck_driver manifest dir")
            .to_path_buf();
        let ok = Command::new(env!("CARGO"))
            .args(["build", "-p", "ckc", "-p", "ck_rt"])
            .current_dir(&workspace)
            .status()
            .is_ok_and(|s| s.success());
        assert!(ok, "failed to build the `ckc` binary and floor library");
    });
    find_near_exe("ckc").expect("`ckc` binary next to the test executable")
}

fn find_near_exe(name: &str) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.ancestors()
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}
