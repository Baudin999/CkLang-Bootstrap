//! Layer 1 of the three-layer pinned-compiler gate.
//!
//! `src/rust/rust-toolchain.toml` pins **1.97.1** because rustc 1.96.0
//! miscompiles `Vec::into_iter()` drop glue: `IntoIter::drop`'s inner
//! `DropGuard` tears down through a clobbered return address, so any hot
//! `into_iter()` intermittently SIGSEGVs. It is layout-fragile — it appears and
//! disappears with unrelated codegen changes — which is exactly what makes a
//! green run on the wrong compiler worthless rather than merely unlucky.
//!
//! `RUSTUP_TOOLCHAIN` in the environment **silently overrides** that pin, with
//! no warning from cargo. The project already guards this in
//! `scripts/lib/toolchain-guard.sh`, sourced by both `scripts/test.sh` and
//! `.githooks/pre-commit` — layers 2 and 3. Both are shell, and neither runs
//! for a bare `cargo test -p <crate>`, which is the normal inner-loop command.
//! On 2026-08-11 that hole let four different test binaries SIGSEGV during one
//! afternoon's work, each time on the miscompiling compiler, with nothing in
//! the output to say so.
//!
//! This is the missing unit tier: it runs under a plain `cargo test`, and it
//! fails loudly rather than letting the suite crash mysteriously later.
//!
//! Two tests, one contract: `toolchain_is_pinned` checks the version rustc
//! reports; `rustc_is_rustup_managed` checks that rustup — not a coincidence
//! — is what produced it (2026-08-12, see its own doc comment). A version
//! match alone was proven insufficient on this repo: a distro-packaged
//! compiler passed it while never having read `rust-toolchain.toml`.
//!
//! It lives in its own integration target rather than in `ck_driver`'s `lib.rs`
//! tests **deliberately**: a build script's `cargo::rustc-env` values reach
//! every target of the package, so nothing about the compile-time constants
//! requires this to sit in the lib — and appending it there would have pushed
//! `lib.rs` past the R3 file-LoC cap, which is a ratchet to be tightened, never
//! raised to accommodate new code.

/// The active rustc must be the one `rust-toolchain.toml` pins.
///
/// Comparison semantics match the shell guard exactly (`case "$active." in
/// "$pinned."*`): a pin may be a *prefix* of the release, so `1.97` pins every
/// `1.97.x`, but anchoring both sides at a version-component boundary stops
/// `1.9` from accepting `1.96.0`. A divergence between this test and the shell
/// guard is itself a bug — the two enforce one contract.
#[test]
fn toolchain_is_pinned() {
    let actual = env!("CKDRIVER_RUSTC_ACTUAL");
    let pinned = env!("CKDRIVER_RUSTC_PINNED");

    if format!("{actual}.").starts_with(&format!("{pinned}.")) {
        return;
    }

    let mut message = format!(
        "\ntoolchain-gate: WRONG COMPILER — refusing to run the gates.\n\n  \
         rust-toolchain.toml pins : {pinned}\n  \
         rustc actually in use    : {actual}\n\n"
    );
    if let Ok(overridden) = std::env::var("RUSTUP_TOOLCHAIN") {
        use std::fmt::Write as _;
        let _ = write!(
            message,
            "  Cause: RUSTUP_TOOLCHAIN={overridden} is exported in your\n  \
             environment, which overrides rust-toolchain.toml. Clear it with:\n\n      \
             unset RUSTUP_TOOLCHAIN\n\n"
        );
    } else {
        message.push_str("  Check for a directory override: rustup override list\n\n");
    }
    message.push_str(
        "  The pin is not cosmetic: rustc 1.96.0 miscompiles Vec::into_iter\n  \
         drop glue and crashes the suite intermittently. A green run on the\n  \
         wrong compiler proves nothing.\n",
    );
    panic!("{message}");
}

/// The rustc that compiled this very build must have come from rustup, not
/// merely have *printed* the pinned version number.
///
/// Discovered 2026-08-12, a second and independent hole from
/// `toolchain_is_pinned` above: on this machine `~/.cargo/bin` was missing
/// from `PATH` entirely, so `cargo`/`rustc` resolved through a shim straight
/// to Arch's system package, `/usr/bin/rustc` — which is not a rustup proxy
/// and never reads `rust-toolchain.toml` at all. Arch happened to package
/// upstream 1.97.1, so `CKDRIVER_RUSTC_ACTUAL` matched `CKDRIVER_RUSTC_PINNED`
/// character for character and `toolchain_is_pinned` passed. But Arch's
/// `1.97.1 (8bab26f4f 2026-07-14) (Arch Linux rust 1:1.97.1-1)` and rustup's
/// `1.97.1 (8bab26f4f 2026-07-14)` are *different builds of the same commit*
/// — Arch links system LLVM, rustup ships its own — and the pin's own comment
/// says the miscompile is layout-fragile: it appears and disappears with
/// unrelated codegen changes. A version-string match cannot tell these two
/// compilers apart.
///
/// So this test does not read a version string at all. It reads
/// `CKDRIVER_RUSTC_PATH`, `build.rs`'s verbatim capture of `$RUSTC` — the
/// exact compiler path *cargo itself* resolved and invoked to compile this
/// build script (see `emit_toolchain_check`). Probing confirmed the
/// mechanism this relies on: when the `cargo` that ran is rustup's own proxy,
/// rustup resolves the toolchain *before* running the build script and sets
/// `$RUSTC` to the resolved compiler's absolute path inside
/// `<RUSTUP_HOME>/toolchains/<toolchain>/bin/rustc` — never the bare word
/// `"rustc"`. A non-rustup `cargo` (Arch's system package, `/usr/bin/cargo`)
/// has no such resolution step and leaves `$RUSTC` as the unresolved literal
/// `"rustc"` for the child process's own PATH lookup. So a `/toolchains/`
/// path component is a positive proof that rustup selected the compiler, not
/// a blacklist of one distro's version-banner suffix (which would only catch
/// Arch and would break the moment the banner's wording changed).
#[test]
fn rustc_is_rustup_managed() {
    let rustc_path = env!("CKDRIVER_RUSTC_PATH");

    if rustc_path.contains("/toolchains/") {
        return;
    }

    panic!(
        "\ntoolchain-gate: RUSTC IS NOT RUSTUP-MANAGED — refusing to run the gates.\n\n  \
         $RUSTC as cargo resolved it : {rustc_path}\n\n  \
         This does not point inside a rustup toolchain directory\n  \
         (<RUSTUP_HOME>/toolchains/<toolchain>/bin/rustc), which means the\n  \
         `cargo` that ran this build never consulted rustup at all — so\n  \
         rust-toolchain.toml's pin was never read, regardless of what version\n  \
         `rustc --version` happens to print. This is exactly how a\n  \
         distro-packaged compiler (e.g. Arch's /usr/bin/rustc) can report the\n  \
         pinned version number while being a different build (different\n  \
         linked LLVM) that can reintroduce the 1.96.0 Vec::into_iter\n  \
         miscompile's failure mode under unrelated codegen changes.\n\n  \
         Remedy: put ~/.cargo/bin ahead of every other entry on PATH so\n  \
         rustup's proxies are found first:\n\n      \
         export PATH=\"$HOME/.cargo/bin:$PATH\"\n"
    );
}
