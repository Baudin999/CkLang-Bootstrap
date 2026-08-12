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

# Fail unless the `rustc` that PATH resolves is rustup's own proxy — i.e.,
# unless rustup is actually the thing that consulted `rust-toolchain.toml`,
# rather than it being a coincidence that whatever binary PATH found happens
# to print the pinned version number.
#
# This is a *second, independent* hole from the `RUSTUP_TOOLCHAIN`/override
# one above, discovered on 2026-08-12: on this very machine, `~/.cargo/bin`
# was missing from PATH entirely, so `rustc`/`cargo` resolved through a mise
# shim straight to Arch's system package, `/usr/bin/rustc` — which is NOT a
# rustup proxy and ignores `rust-toolchain.toml` outright. Arch happened to
# package upstream 1.97.1, so `rustc --version` matched the pin character for
# character and the check above passed. But Arch's
# `1.97.1 (8bab26f4f 2026-07-14) (Arch Linux rust 1:1.97.1-1)` and rustup's
# `1.97.1 (8bab26f4f 2026-07-14)` are *different builds of the same commit* —
# Arch links system LLVM, rustup ships its own — and the pin's own comment
# says the miscompile is layout-fragile: it appears and disappears with
# unrelated codegen changes. A version-string match proves nothing about
# which binary actually ran.
#
# So this check does not read a version string at all. rustup installs its
# proxies (`rustc`, `cargo`, …) in its bin dir (`$CARGO_HOME/bin`, normally
# `~/.cargo/bin`) as symlinks or hardlinks to the `rustup` binary itself,
# which re-execs the pinned toolchain's real compiler; a distro-packaged
# compiler is a standalone ELF that has never heard of `rust-toolchain.toml`.
# Comparing the on-disk identity (inode, via `stat -L` so either a symlink or
# a hardlink resolves) of `command -v rustc` against `command -v rustup`
# proves the *mechanism* directly: same file on disk, not "printed the same
# number". This is deliberately a positive proof that rustup is selecting the
# compiler, not a blacklist of `/usr/bin/rustc` or an "(Arch Linux …)" suffix
# — a blacklist would only catch this one distro.
assert_rustup_selected() {
    local rustc_path rustup_path

    rustc_path="$(command -v rustc 2>/dev/null)"
    if [ -z "$rustc_path" ]; then
        echo "toolchain-guard: no rustc on PATH" >&2
        return 1
    fi

    rustup_path="$(command -v rustup 2>/dev/null)"
    if [ -z "$rustup_path" ]; then
        echo "" >&2
        echo "toolchain-guard: RUSTUP NOT ON PATH — refusing to run the gates." >&2
        echo "" >&2
        echo "  rustc resolves to : $rustc_path" >&2
        echo "  rustup             : not found on PATH" >&2
        echo "" >&2
        echo "  With rustup itself unreachable, there is no way to confirm the" >&2
        echo "  rustc above came from rustup rather than a distro package or a" >&2
        echo "  version manager shim that happens to report the pinned" >&2
        echo "  version — which is exactly how this machine's pin went" >&2
        echo "  inert (2026-08-12): a mise shim resolved rustc straight to" >&2
        echo "  Arch's system package, never consulting rust-toolchain.toml." >&2
        echo "" >&2
        echo "  Remedy: put ~/.cargo/bin ahead of every other entry on PATH" >&2
        echo "  so rustup (and its rustc/cargo proxies) are found first:" >&2
        echo "" >&2
        echo "      export PATH=\"\$HOME/.cargo/bin:\$PATH\"" >&2
        echo "" >&2
        return 1
    fi

    # rustup's proxies are the `rustup` binary itself under another name
    # (symlink or hardlink); `stat -L` follows either, so comparing device +
    # inode proves they are literally the same file regardless of which
    # installation style rustup used.
    local rustc_id rustup_id
    rustc_id="$(stat -L -c '%d:%i' "$rustc_path" 2>/dev/null)"
    rustup_id="$(stat -L -c '%d:%i' "$rustup_path" 2>/dev/null)"

    if [ -n "$rustc_id" ] && [ "$rustc_id" = "$rustup_id" ]; then
        return 0
    fi

    echo "" >&2
    echo "toolchain-guard: RUSTC IS NOT RUSTUP-MANAGED — refusing to run the gates." >&2
    echo "" >&2
    echo "  rustc on PATH  : $rustc_path" >&2
    echo "  rustup on PATH : $rustup_path" >&2
    echo "" >&2
    echo "  These are two different binaries: the rustc PATH resolves did not" >&2
    echo "  come from rustup, so rust-toolchain.toml's pin was never" >&2
    echo "  consulted — whatever version it happens to print is a" >&2
    echo "  coincidence, not a guarantee. This is exactly how a" >&2
    echo "  distro-packaged compiler (e.g. Arch's /usr/bin/rustc) can print" >&2
    echo "  the pinned version number while being a different build" >&2
    echo "  (different linked LLVM) that can reintroduce the 1.96.0" >&2
    echo "  Vec::into_iter miscompile's failure mode under unrelated codegen" >&2
    echo "  changes." >&2
    echo "" >&2
    echo "  Remedy: put ~/.cargo/bin ahead of every other entry on PATH so" >&2
    echo "  rustup's proxies are found first, e.g.:" >&2
    echo "" >&2
    echo "      export PATH=\"\$HOME/.cargo/bin:\$PATH\"" >&2
    echo "" >&2
    return 1
}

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
        "$pinned."*)
            # The version string matches, but a version string is not a
            # mechanism — confirm rustup is actually the thing that selected
            # this compiler (see assert_rustup_selected's comment above).
            assert_rustup_selected
            return $?
            ;;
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
