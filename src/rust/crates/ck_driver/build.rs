//! Assemble the freestanding crt (`crt/ck_start.s`) into `ck_start.o`.
//!
//! FS1→FS8 (`docs/stdlib.md` §8): every binary links **freestanding** — `cc
//! -nostdlib -static -no-pie <program.o> ck_start.o` — no libc, no Rust
//! runtime. `ck_start.o` is the hand-written trampoline object (`_start` + a
//! generic `ck_syscall`, `docs/stdlib.md` §6.1), the ONLY assembly in the system.
//! We assemble it here, at driver build time, into the profile's target
//! directory *next to* the `ckc` binary, so [`ck_driver::link::find_crt`]
//! locates it (a search up the running exe's ancestor directories).
//! `scripts/deploy.sh` copies it into `~/.local/libexec` beside `ckc` for the
//! installed compiler.

use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    // Gate 1 of 3: Capture the actual rustc version and the pinned version as
    // compile-time constants. This test gate runs whenever the project builds
    // and is verified by `tests/toolchain_gate.rs`.
    //
    // `$RUSTC` is set by cargo to the compiler actually in use; fallback to
    // `rustc` for local builds. The pin file must be re-checked whenever it
    // changes or when `$RUSTUP_TOOLCHAIN` is exported.
    emit_toolchain_check();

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
    // whose child is the `build` directory — the same dir cargo drops `ckc`
    // into, so a `find_crt` search up the exe's ancestors reaches
    // `ck_start.o`.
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

/// Emit the actual rustc version and pinned rustc version as compile-time constants
/// for use by the toolchain gate test. This captures the compiler that cargo actually
/// invoked (not the one `rust-toolchain.toml` says it should have).
fn emit_toolchain_check() {
    // `$RUSTC` is the exact compiler path cargo resolved and invoked for this
    // build — respected below, with a bare `rustc` fallback for the (never
    // exercised by cargo) case where it is unset. Emitted verbatim as
    // `CKDRIVER_RUSTC_PATH`: see `toolchain_pin.rs`'s `rustc_is_rustup_managed`
    // for why this path — not the version string — is what proves rustup, not
    // a coincidence, resolved the compiler.
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());
    println!("cargo::rustc-env=CKDRIVER_RUSTC_PATH={rustc}");
    println!("cargo::rerun-if-env-changed=RUSTC");

    // The compiler actually being used (what cargo invoked).
    let rustc_actual = get_actual_rustc_version(&rustc);
    println!("cargo::rustc-env=CKDRIVER_RUSTC_ACTUAL={rustc_actual}");

    // The compiler the project pins in `rust-toolchain.toml`.
    let manifest = PathBuf::from(env("CARGO_MANIFEST_DIR"));
    let repo_root = manifest
        .ancestors()
        .nth(4)
        .expect("repo root is four ancestors above the ck_driver manifest dir");
    let pin_file = repo_root.join("src/rust/rust-toolchain.toml");

    let rustc_pinned = read_pinned_rustc(&pin_file).unwrap_or_else(|e| {
        panic!(
            "failed to read pinned rustc from {}: {e}",
            pin_file.display(),
        )
    });
    println!("cargo::rustc-env=CKDRIVER_RUSTC_PINNED={rustc_pinned}");

    // Re-check whenever the pin file changes or RUSTUP_TOOLCHAIN is exported.
    println!("cargo::rerun-if-changed={}", pin_file.display());
    println!("cargo::rerun-if-env-changed=RUSTUP_TOOLCHAIN");
}

/// Query the actual rustc version that cargo is using, by invoking the exact
/// `rustc` path cargo resolved (see [`emit_toolchain_check`]).
fn get_actual_rustc_version(rustc: &str) -> String {
    let output = Command::new(rustc)
        .arg("--version")
        .output()
        .unwrap_or_else(|e| panic!("failed to run `{rustc} --version`: {e}"));

    assert!(
        output.status.success(),
        "`{rustc} --version` exited non-zero"
    );

    let version_line =
        String::from_utf8(output.stdout).expect("rustc --version output is not valid UTF-8");

    // Output is "rustc X.Y.Z (...)", extract the version number.
    version_line
        .split_whitespace()
        .nth(1)
        .expect("rustc --version output malformed")
        .to_string()
}

/// Read the `channel = "..."` value from the `rust-toolchain.toml` pin file.
fn read_pinned_rustc(pin_file: &Path) -> Result<String, String> {
    let content =
        std::fs::read_to_string(pin_file).map_err(|e| format!("could not read file: {e}"))?;

    for line in content.lines() {
        // Match `channel = "X.Y.Z"` or `channel = "X.Y"` (ignoring comments).
        if let Some(rest) = line.trim_start().strip_prefix("channel") {
            let rest = rest.trim_start();
            if let Some(rest) = rest.strip_prefix('=') {
                let rest = rest.trim_start();
                if let Some(version) = rest.strip_prefix('"').and_then(|s| s.split('"').next())
                    && !version.is_empty()
                {
                    return Ok(version.to_string());
                }
            }
        }
    }

    Err("no `channel = \"...\"` found".to_string())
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
