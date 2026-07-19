//! The **first HTTP request this compiler's output ever serves** — wire framing,
//! wayward streaming, and typed-route matching composed, all pure CkLang over the
//! floor. A `-> Int` `fn main` opens a single-process loopback TCP connection
//! (the four socket leaves proven by `io_tcp_wayward`), has the CLIENT serialize
//! a real `GET /api/users/42 HTTP/1.1` request whose ~368 bytes overflow one
//! 256-byte way, STREAMS it SERVER-side through the pure-CkLang `Wayward.ck`
//! 4-way rotating slot-buffer (`read_bytes`/`current` until `Http::find_blank`
//! sees the CRLFCRLF terminator), parses it with `Http.ck`
//! (`parse_request_line` → method span `GET`; `find_blank` → headers;
//! `content_length` == 0), route-matches the path span against
//! `/api/users/{id: Int}` through `RouteParser::match_route` (1 capture,
//! `parse_int` == 42), serializes a fixed `HTTP/1.1 200 OK` / `user-42` response,
//! and has the CLIENT parse the status line (`parse_int` == 200),
//! `content_length` == 7, and the body bytes `user-42` — exiting `42` iff every
//! guard held. The ways are laid end-to-end over one region, so a request that
//! fits the window is contiguous memory and a header straddling two ways needs no
//! copy (`plan_http.md` §2.1).
//!
//! The wire, the framing, the routing, and the response are 100% CkLang over the
//! registered floor ISA (`Floor::load::<u8>`, `while<N>` loops, `Bytes::copy` /
//! `of_str` / `str_len`, raw socket syscalls) — NO production Rust, NO new
//! intrinsic, NO floor change. The remaining assertions are the "Done when"
//! no-libc freestanding properties (empty `NEEDED`, empty `nm -u`, no
//! libc/`ck_rt` symbols, low KB). Resolves against the **live** freestanding
//! stdlib (`tests/corpus/stdlib`, including `Http.ck` / `RouteParser.ck` /
//! `Wayward.ck` / `Bytes.ck`).
//!
//! Docker + host binutils (`readelf`, `nm`) are hard requirements, so this is not
//! `#[ignore]`d; a process-unique work name plus a `Drop` guard keep it
//! parallel-safe and leak-free. Single-process loopback TCP inside the default
//! Docker bridge is allowed (368 B / 45 B ≪ the socket buffers, so no write
//! blocks; the server reads only to the header terminator, so it never blocks
//! awaiting more), so no network setup is needed and the run cannot deadlock.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};

/// Exit 42 iff every socket guard held, the request streamed + parsed, the route
/// matched (id == 42), and the response round-tripped (status 200, body `user-42`).
const EXPECTED_EXIT: i32 = 42;

/// A `-> Int` `fn main` serves one loopback HTTP GET round-trip — client
/// serializes the request, server streams it through the `Wayward.ck` buffer,
/// parses it with `Http.ck`, matches the route with `RouteParser.ck`, answers
/// 200, and the client parses the response — exiting 42 iff every guard held; the
/// linked binary is freestanding (empty NEEDED, no undefined symbols, no
/// libc/`ck_rt` symbols, low KB).
#[test]
fn fn_main_serves_one_http_get_round_trip_over_loopback_freestanding() {
    let app_name = "http_loopback";
    let name = unique_name(&format!("ck-{app_name}"));
    let guard = Teardown::new(&name);
    let app = corpus_app(app_name);

    let exit = run_ck(&name, &app);

    // (1) exit code == 42 — every guard held: the socket scaffolding
    // (setsockopt/bind/listen/getsockname/connect/accept4), the server streamed
    // the full 368-byte request through the wayward, parse_request_line +
    // method == GET + request Content-Length == 0, the path matched
    // `/api/users/{id: Int}` (1 capture, id == 42), and the client parsed the
    // response (status 200, Content-Length 7, body `user-42`). A distinct non-42
    // code names the failing class (see the app header).
    assert_eq!(
        exit, EXPECTED_EXIT,
        "the HTTP loopback round-trip `{app_name}` should exit {EXPECTED_EXIT} \
         (1=listener socket, 2=setsockopt, 3=bind, 4=listen, 5=getsockname, \
         6=client socket, 7=connect, 8=accept4, 9=recv total, 10=request-line \
         parse, 11=method, 12=request content-length, 13=route count, 14=id, \
         15=response read, 16=status-line parse, 17=status code, \
         18=response content-length, 19=body bytes)"
    );

    // The linked binary lands in the container bind-mount, named after the app dir.
    let binary = ck_driver::run::work_dir_for(&name).join(app_name);
    assert!(
        binary.is_file(),
        "the linked freestanding binary should exist at {}",
        binary.display()
    );

    // (2) empty NEEDED — no dynamic dependency (the wire is raw syscalls + math).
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

    // (4) no libc / `ck_rt` symbols — the HTTP stack is native CkLang over the floor.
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
        "a freestanding HTTP-loopback binary should be low KB, was {size} bytes"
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
