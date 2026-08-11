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
