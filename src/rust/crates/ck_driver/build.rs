//! Assemble the freestanding crt (`crt/ck_start.s`) into `ck_start.o`.
//!
//! FS1 (`stdlib.md` §8): the `fn main` vehicle links **freestanding** — `cc
//! -nostdlib -static -no-pie <program.o> ck_start.o` — with no libc and no
//! `libck_rt.a`. `ck_start.o` is the hand-written trampoline object (`_start` +
//! a generic `ck_syscall`, `stdlib.md` §6.1). We assemble it here, at driver
//! build time, into the profile's target directory *next to* `libck_rt.a` and
//! the `ckc` binary, so [`ck_driver::link::find_crt`] locates it the same way
//! [`ck_driver::link::find_floor_lib`] locates the floor library (a search up
//! the running exe's ancestor directories). `scripts/deploy.sh` copies it into
//! `~/.local/libexec` beside `libck_rt.a` for the installed compiler.

use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    // `crt/ck_start.s` lives at the repo root: <repo>/src/rust/crates/ck_driver
    // is CARGO_MANIFEST_DIR, so the repo root is four ancestors up.
    let manifest = PathBuf::from(env("CARGO_MANIFEST_DIR"));
    let repo_root = manifest
        .ancestors()
        .nth(4)
        .expect("repo root is four ancestors above the ck_driver manifest dir");
    let asm = repo_root.join("crt").join("ck_start.s");
    assert!(
        asm.is_file(),
        "freestanding crt source not found at {}",
        asm.display()
    );

    // The profile target dir (`target/<profile>`) is the ancestor of OUT_DIR
    // whose child is the `build` directory — the same dir cargo drops `ckc` and
    // the `libck_rt.a` staticlib into, so a `find_crt` search up the exe's
    // ancestors reaches `ck_start.o` exactly as it reaches `libck_rt.a`.
    let out_dir = PathBuf::from(env("OUT_DIR"));
    let profile_dir = profile_dir(&out_dir);
    let object = profile_dir.join("ck_start.o");

    // `cc -c` drives GNU `as` to assemble the `.s` into a relocatable object.
    // No libc, no PIE: the object is linked into a `-no-pie -static -nostdlib`
    // binary (`link::link_executable_freestanding_at`).
    let status = Command::new("cc")
        .arg("-c")
        .arg(&asm)
        .arg("-o")
        .arg(&object)
        .status()
        .expect("run `cc -c` to assemble the freestanding crt");
    assert!(
        status.success(),
        "`cc -c {}` failed to assemble the freestanding crt",
        asm.display()
    );

    println!("cargo:rerun-if-changed={}", asm.display());
}

/// Read a required build-script environment variable, panicking with its name if
/// cargo did not set it (it always does for the two we read).
fn env(key: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| panic!("cargo must set {key} for build scripts"))
}

/// The profile target directory for `OUT_DIR`
/// (`target/<profile>/build/<pkg>-<hash>/out`): the ancestor whose *child* is the
/// `build` directory. Robust to nested / renamed target dirs (workspace, custom
/// `CARGO_TARGET_DIR`) where a fixed number of `..` would not be.
fn profile_dir(out_dir: &Path) -> PathBuf {
    out_dir
        .ancestors()
        .find(|a| a.file_name().is_some_and(|n| n == "build"))
        .and_then(Path::parent)
        .expect("OUT_DIR sits under a `build` directory inside the profile target dir")
        .to_path_buf()
}
