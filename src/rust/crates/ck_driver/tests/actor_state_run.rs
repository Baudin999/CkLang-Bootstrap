//! The **region-law stone** (`plan_actor_state.md` §0/§8 steps 4+5): an
//! actor-scope `let mut` binding lives in the actor's REGION and persists
//! across separate receiver-taking calls over one instance.
//!
//! `tests/corpus/actor_state` runs the whole generated lifecycle: Bootstrap →
//! `Actor::start` (region acquired off the record fold; the record
//! default-initialized ONCE over that region — the seated literal), the user
//! `spawn` receives the REGION as `c` (records pass by reference), two helper
//! calls mutate the binding in place (14 + 28), a third observes 42 and
//! prints it, and `stop()` releases the region (§3a). `RUNTIME_TESTED`:
//! container-proven output `42`, exit 0.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;

#[test]
fn actor_state_persists_across_receiver_calls_and_stop_releases() {
    let root = repo_root();
    let output = Command::new(ck_binary())
        .args(["--container", ck_driver::container::TEST_CONTAINER, "run"])
        .arg(root.join("tests/corpus/actor_state"))
        .output()
        .expect("spawn ckc");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        output.status.code(),
        Some(0),
        "actor_state exits clean; stderr:\n{stderr}"
    );
    assert_eq!(
        stdout.trim(),
        "42",
        "the second call observes the first's mutation over the SAME region \
         (14 + 28 = 42); stdout:\n{stdout}"
    );
}

fn repo_root() -> PathBuf {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest
        .ancestors()
        .nth(4)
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
