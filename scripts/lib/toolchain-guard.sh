#!/usr/bin/env bash
# The toolchain the gates MUST run on — sourced by both `scripts/test.sh` and
# `.githooks/pre-commit` so the two cannot drift.
#
# `src/rust/rust-toolchain.toml` pins the compiler, and that pin is load-bearing:
# rustc 1.96.0 miscompiles the `Vec::into_iter()` drop glue, which surfaces as an
# intermittent SIGSEGV/SIGABRT in whichever hot `into_iter()` the codegen layout
# happens to expose (see the pin's own comment for the measurements).
#
# But a pin in a file is not a guarantee. `RUSTUP_TOOLCHAIN` in the environment
# **silently overrides `rust-toolchain.toml`** — no warning from cargo, no note in
# the build output — and on this machine it was in fact exported as `1.96.0`,
# which is how the gates kept running on the miscompiling compiler after the pin
# had already been raised. A directory override (`rustup override set`) does the
# same thing more quietly still.
#
# So the gates verify what they actually got rather than trusting what they asked
# for. This is the third layer of the same contract: the pin declares it, this
# check enforces it locally, and it fails loud rather than producing a green run
# on the wrong compiler.
#
# Usage: `source scripts/lib/toolchain-guard.sh; assert_pinned_toolchain "$RUST_ROOT"`

# Fail unless the active rustc is the one `rust-toolchain.toml` pins.
assert_pinned_toolchain() {
    local rust_root="$1"
    local pin_file="$rust_root/rust-toolchain.toml"

    if [ ! -f "$pin_file" ]; then
        echo "toolchain-guard: no $pin_file to check against" >&2
        return 1
    fi

    # The `channel = "X"` value, ignoring comments.
    local pinned
    pinned="$(sed -n 's/^[[:space:]]*channel[[:space:]]*=[[:space:]]*"\([^"]*\)".*/\1/p' "$pin_file" | head -1)"
    if [ -z "$pinned" ]; then
        echo "toolchain-guard: no channel pinned in $pin_file" >&2
        return 1
    fi

    local active
    active="$(cd "$rust_root" && rustc --version 2>/dev/null | awk '{print $2}')"
    if [ -z "$active" ]; then
        echo "toolchain-guard: could not run rustc" >&2
        return 1
    fi

    # A pin may be a prefix of the release ("1.97" pins every 1.97.x), so anchor
    # the comparison at a version-component boundary rather than a bare substring
    # — otherwise "1.9" would happily accept 1.96.0.
    case "$active." in
        "$pinned."*) return 0 ;;
    esac

    echo "" >&2
    echo "toolchain-guard: WRONG COMPILER — refusing to run the gates." >&2
    echo "" >&2
    echo "  rust-toolchain.toml pins : $pinned" >&2
    echo "  rustc actually in use    : $active" >&2
    echo "" >&2
    if [ -n "${RUSTUP_TOOLCHAIN:-}" ]; then
        echo "  Cause: RUSTUP_TOOLCHAIN=$RUSTUP_TOOLCHAIN is exported in your" >&2
        echo "  environment, which overrides rust-toolchain.toml. Clear it with:" >&2
        echo "" >&2
        echo "      unset RUSTUP_TOOLCHAIN" >&2
    else
        echo "  Check for a directory override: rustup override list" >&2
    fi
    echo "" >&2
    echo "  The pin is not cosmetic: rustc 1.96.0 miscompiles Vec::into_iter" >&2
    echo "  drop glue and crashes the suite intermittently. A green run on the" >&2
    echo "  wrong compiler proves nothing." >&2
    echo "" >&2
    return 1
}
