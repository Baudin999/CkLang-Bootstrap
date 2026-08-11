//! The one way an integration test reaches the real `ckc` binary.
//!
//! Fourteen test targets drive `ckc` as a child process, and every one of them
//! carried its own byte-identical copy of this: thirteen were literally the same
//! function, and the fourteenth (`sizes_query`) had drifted into a weaker variant
//! that located the binary but never built it, so it depended on some *other*
//! test having run first. That is the shape of duplication that goes wrong
//! silently — a fix applied to one copy and not the other thirteen reads as
//! working code in review.
//!
//! This is a `tests/common/` module rather than a target: Cargo only promotes a
//! subdirectory to a test target when it holds a `main.rs`, so `mod.rs` is
//! compiled *into* each test binary that declares `mod common;`.
//!
//! # Why the nested `cargo build` is here and not in the caller
//!
//! `ckc` is a different package from `ck_driver`, so Cargo gives this test binary
//! no `CARGO_BIN_EXE_ckc` for it (that env var covers only the *same* package's
//! bins) and no ordering guarantee that `ckc` is built before a `ck_driver` test
//! runs. The nested `cargo build -p ckc` is what closes that gap. It is a
//! fingerprint check in the common case, and [`Once`] holds it to one call per
//! test binary.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;

/// Set by `scripts/test.sh` once it has built `ckc` itself, to skip the nested
/// `cargo build -p ckc` below.
///
/// The build is a no-op fingerprint check, but Cargo still has to start, read the
/// workspace, and take the target-dir lock — and it happens once per *test
/// binary*, so the suite pays it fourteen times over for a binary that a single
/// up-front build already produced. A bare `cargo test` (no harness, no env var)
/// keeps building it, so the default stays self-sufficient: this is an assertion
/// the caller earns, never an assumption the tests make.
const SKIP_BUILD: &str = "CK_TEST_CKC_PREBUILT";

/// Build (once per test binary) and locate the `ckc` binary.
///
/// # Panics
/// If `cargo build -p ckc` fails, or the binary is not next to the test
/// executable afterwards.
pub fn ck_binary() -> PathBuf {
    static BUILD: Once = Once::new();
    BUILD.call_once(|| {
        if std::env::var_os(SKIP_BUILD).is_some() {
            return;
        }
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
