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
# So this check does not read a version string at all. It asks the compiler
# where its own sysroot is. rustup installs every toolchain under
# `<RUSTUP_HOME>/toolchains/<name>/` and its proxies re-exec the selected
# toolchain's real compiler from there, so a rustup-selected rustc always
# reports a sysroot containing a `/toolchains/` component; a distro-packaged
# compiler reports its install prefix (`/usr`) and has never heard of
# `rust-toolchain.toml`. Measured on this machine:
#
#     /usr/bin/rustc --print sysroot     → /usr
#     ~/.cargo/bin/rustc --print sysroot → ~/.rustup/toolchains/1.97.1-x86_64-…
#
# That is a positive proof that rustup selected the compiler, not a blacklist
# of `/usr/bin/rustc` or an "(Arch Linux …)" suffix — a blacklist would only
# catch this one distro. It is also the *same* `/toolchains/` proof that layer
# 1 applies to `$RUSTC` (`ck_driver/tests/toolchain_pin.rs`), so the three
# layers enforce one contract rather than three approximations of it.
#
# It replaces an inode comparison of `command -v rustc` against
# `command -v rustup`, which had a hole this machine walked straight into on
# 2026-08-12. That check asked "are these the same file?", reasoning that
# rustup's proxies are all the `rustup` binary under other names. But *any*
# multiplexer satisfies it: mise installs its shims as symlinks to
# `/usr/bin/mise`, and a stale `mise/shims/rustup` left behind after
# `mise uninstall rust` sat on PATH next to a stale `mise/shims/rustc`. Both
# resolved to inode 31:12625078 (`/usr/bin/mise`), the identity test passed,
# and both shims fell through to Arch's `/usr/bin/rustc`. Layers 2 and 3 went
# green on the unpinned compiler; only layer 1's `$RUSTC` check caught it.
# Ask the compiler about itself — never ask two launchers whether they are
# related.
assert_rustup_selected() {
    local rust_root="$1"
    local rustc_path sysroot

    rustc_path="$(command -v rustc 2>/dev/null)"
    if [ -z "$rustc_path" ]; then
        echo "toolchain-guard: no rustc on PATH" >&2
        return 1
    fi

    # Run from the repo so the sysroot reported is the toolchain rustup
    # actually selects *here* — i.e. the one rust-toolchain.toml asked for.
    sysroot="$(cd "$rust_root" && rustc --print sysroot 2>/dev/null)"
    case "$sysroot" in
        */toolchains/*) return 0 ;;
    esac

    echo "" >&2
    echo "toolchain-guard: RUSTC IS NOT RUSTUP-MANAGED — refusing to run the gates." >&2
    echo "" >&2
    echo "  rustc on PATH     : $rustc_path" >&2
    echo "  its own sysroot   : ${sysroot:-<rustc --print sysroot failed>}" >&2
    echo "" >&2
    echo "  That sysroot is not inside a rustup toolchain directory" >&2
    echo "  (<RUSTUP_HOME>/toolchains/<toolchain>), so the rustc PATH" >&2
    echo "  resolved did not come from rustup and rust-toolchain.toml's pin" >&2
    echo "  was never consulted — whatever version it happens to print is a" >&2
    echo "  coincidence, not a guarantee. This is exactly how a" >&2
    echo "  distro-packaged compiler (e.g. Arch's /usr/bin/rustc, sysroot" >&2
    echo "  /usr) can print the pinned version number while being a" >&2
    echo "  different build (different linked LLVM) that can reintroduce the" >&2
    echo "  1.96.0 Vec::into_iter miscompile's failure mode under unrelated" >&2
    echo "  codegen changes." >&2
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

    # No rustc at all is now the LIKELIEST failure on a correctly-configured
    # machine, not an exotic one: with the distro's rust package removed
    # (2026-08-12) there is no /usr/bin/rustc left to silently stand in, so a
    # PATH that loses ~/.cargo/bin produces nothing rather than the wrong
    # compiler. That is the outcome we want — but it deserves the same remedy
    # text as the wrong-compiler case, or the next person sees four words and
    # has to come read this file to learn what to do.
    if ! command -v rustc >/dev/null 2>&1; then
        echo "" >&2
        echo "toolchain-guard: NO RUSTC ON PATH — refusing to run the gates." >&2
        echo "" >&2
        echo "  rustup's proxies live in ~/.cargo/bin, and nothing else on this" >&2
        echo "  machine provides rustc (the distro package was removed" >&2
        echo "  deliberately, so a PATH accident fails loudly here instead of" >&2
        echo "  silently building on an unpinned compiler)." >&2
        echo "" >&2
        echo "  Remedy: put ~/.cargo/bin ahead of every other entry on PATH:" >&2
        echo "" >&2
        echo "      export PATH=\"\$HOME/.cargo/bin:\$PATH\"" >&2
        echo "" >&2
        echo "  If that is already in your shell rc, check it is reaching" >&2
        echo "  NON-interactive shells too — ~/.bashrc returns early for them," >&2
        echo "  so agents, IDE test runners and scripts can miss it." >&2
        echo "" >&2
        return 1
    fi

    local active
    active="$(cd "$rust_root" && rustc --version 2>/dev/null | awk '{print $2}')"
    if [ -z "$active" ]; then
        echo "toolchain-guard: rustc is on PATH but did not run: $(command -v rustc)" >&2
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
            assert_rustup_selected "$rust_root"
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
