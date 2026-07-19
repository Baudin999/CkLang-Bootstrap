//! The **completion of the runtime proof of all ten IO floor leaves** and the
//! **first TCP connection** this compiler's output ever opens — plus the **first
//! stream-through-wayward composition** sourced from a socket. A `-> Int`
//! `fn main` opens a listening `AF_INET`/`SOCK_STREAM` socket, proves
//! `Floor::setsockopt` (`SO_REUSEADDR`), binds to port 0 + `Floor::listen`s,
//! discovers the port (`Floor::getsockname`), `Floor::connect`s a second socket
//! over loopback, `Floor::accept4`s the queued connection, sends 768 bytes on the
//! client and STREAMS them on the server through the pure-CkLang `Wayward.ck`
//! 4-way rotating slot-buffer (`read_bytes`/`current`/`lookback`/`rotate`), then
//! echoes the checksum back — exiting `42` iff every syscall guard held, the
//! 768-byte pattern checksummed exactly (97920), every lookback residency probe
//! held, AND the reverse-direction ack round-tripped. Every `sockaddr_in` is
//! spelled byte by byte in an mmapped `Region` (no libc, no `htons`).
//!
//! `io_udp_echo` proved `socket`/`bind`/`getsockname`/`sendto`/`recvfrom`;
//! `io_file_wayward` proved `read_bytes` (+ `openat`/`write_bytes`/`close`). This
//! stone proves the four that remained — `connect`/`listen`/`accept4`/
//! `setsockopt` — so all ten IO leaves declared in the 2026-07-19 floor widening
//! are now run. The leaves lower through the generic 6-arg syscall trampoline and
//! the `PassThrough` marshal (their `Region` args rebased by the same generic
//! `emit_syscall_arg` law), so the binary stays freestanding: the remaining
//! assertions are the no-libc properties — empty `NEEDED`, empty `nm -u`, no
//! libc/`ck_rt` symbols, low KB. Resolves against the **live** freestanding
//! stdlib (`tests/corpus/stdlib`), including `Wayward.ck`.
//!
//! Docker + host binutils (`readelf`, `nm`) are hard requirements, so this is not
//! `#[ignore]`d; a process-unique work name plus a `Drop` guard keep it
//! parallel-safe and leak-free. Single-process loopback TCP inside the default
//! Docker bridge is allowed (768 bytes ≪ the socket buffers, so no send blocks;
//! `accept4` runs after `connect` has queued the connection), so no network setup
//! is needed and the run cannot deadlock.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};

/// Exit 42 iff every socket guard held, the 768-byte stream checksummed exactly,
/// every lookback held, and the reverse-direction ack round-tripped.
const EXPECTED_EXIT: i32 = 42;

/// A `-> Int` `fn main` opens a loopback TCP connection through the last four
/// socket floor leaves (setsockopt/listen/connect/accept4), streams 768 bytes
/// server-side through the `Wayward.ck` rotating slot-buffer, echoes the checksum
/// back, and exits 42 iff every guard held; the linked binary is freestanding
/// (empty NEEDED, no undefined symbols, no libc/`ck_rt` symbols, low KB).
#[test]
fn tcp_stream_flows_through_the_wayward_over_loopback_freestanding() {
    let app_name = "io_tcp_wayward";
    let name = unique_name(&format!("ck-{app_name}"));
    let guard = Teardown::new(&name);
    let app = corpus_app(app_name);

    let exit = run_ck(&name, &app);

    // (1) exit code == 42 — every socket guard held (setsockopt/bind/listen/
    // getsockname/connect/accept4/write_bytes), the 768-byte stream checksummed
    // to 97920 through the wayward, every lookback residency probe held, and the
    // reverse-direction ack round-tripped. A distinct non-42 code names the
    // failing class (see the app header).
    assert_eq!(
        exit, EXPECTED_EXIT,
        "the TCP loopback wayward stream `{app_name}` should exit {EXPECTED_EXIT} \
         (1=listener socket, 2=setsockopt, 3=bind, 4=listen, 5=getsockname, \
         6=client socket, 7=connect, 8=accept4, 9=write count, 10=stream total, \
         11=checksum, 12=lookback, 13=ack read count, 14=ack mismatch)"
    );

    // The linked binary lands in the container bind-mount, named after the app dir.
    let binary = ck_driver::run::work_dir_for(&name).join(app_name);
    assert!(
        binary.is_file(),
        "the linked freestanding binary should exist at {}",
        binary.display()
    );

    // (2) empty NEEDED — no dynamic dependency (sockets are raw syscalls, no libc).
    let dynamic = readelf_d(&binary);
    assert!(
        !dynamic.contains("NEEDED"),
        "a freestanding static ELF must have no `NEEDED` entries; `readelf -d` was:\n{dynamic}"
    );

    // (3) no undefined symbols — every reference (incl. `ck_syscall`) is resolved.
    let undefined = nm_undefined(&binary);
    assert!(
        undefined.trim().is_empty(),
        "a freestanding binary must have no undefined symbols; `nm -u` was:\n{undefined}"
    );

    // (4) no libc / `ck_rt` symbols — the socket family is native syscalls.
    let symbols = nm_all(&binary);
    for forbidden in ["ck_rt", "printf", "malloc", "__libc"] {
        assert!(
            !symbols.contains(forbidden),
            "a freestanding binary must reference no `{forbidden}` symbol; `nm` contained it"
        );
    }

    // (5) low KB.
    let size = std::fs::metadata(&binary).expect("binary metadata").len();
    assert!(
        size < 100 * 1024,
        "a freestanding TCP-wayward binary should be low KB, was {size} bytes"
    );

    drop(guard);
}

// -- harness -----------------------------------------------------------------

/// `ckc --container <shared> --work <name> run <app> --stdlib <repo>/tests/corpus/stdlib`,
/// returning the process exit code.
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

/// Removes this run's work subdir on drop. The shared container persists across
/// gates (many share it), so teardown only reclaims this run's per-run state.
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

/// A process-unique work name so concurrent tests never contend.
fn unique_name(prefix: &str) -> String {
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}-{}-{seq}", std::process::id())
}

/// The corpus app directory `<repo>/tests/corpus/<name>`.
fn corpus_app(name: &str) -> PathBuf {
    repo_root().join("tests").join("corpus").join(name)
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

/// Build (once) and locate the `ckc` binary, returning its path.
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
