#!/usr/bin/env bash
# Resolve the PINNED bootstrap `ckc` — the one tool `src/cklang` compiles
# against (owner, 2026-08-17).
#
# THE MODEL
#   The bootstrap is a TOOL, not a codebase we live in. It is built once, in
#   its own repo, and lands here as a versioned TOOLCHAIN DIRECTORY — present
#   on disk, deliberately NOT in git (see .gitignore: ~9.5M a version, kept
#   forever, from a source tree that is not public):
#
#       bin/ckc-bootstrap-v<N>/ckc          the compiler
#       bin/ckc-bootstrap-v<N>/ck_start.o   the freestanding crt
#
#   A directory, not a file, because `ckc` is not self-sufficient: it resolves
#   the crt beside its own executable (ck_driver/src/link.rs:41) and refuses
#   to link without it. The pinned thing is therefore everything `ckc` needs
#   to produce a binary — pinning only the compiler would pin half a tool and
#   leave the other half floating in a build tree.
#
#   `scripts/.env` names the version in force. To move to a new bootstrap you
#   bump it THERE — never by pointing a script somewhere else. That is the
#   whole coupling between the two repos: one directory and three lines.
#
#   Work on the bootstrap happens only when `ckc.ck` needs it. A defect that
#   does not block `ckc.ck` stays a BROKEN cell in the bootstrap repo's
#   capability matrix and is fixed when — and only when — it starts blocking.
#
# WHY THE SHA IS PART OF THE PIN
#   A version STRING is a label; a hash is the identity. `corpus-selfhost.sh`
#   already makes the emitted compiler a function of the bootstrap's bytes,
#   so a mislabelled binary would silently produce a different image under a
#   name that claims otherwise. The pin therefore carries the sha256 and this
#   file refuses on mismatch: declared == actual, both directions (Law 4).
#
# WHY THERE IS NO FALLBACK
#   There is deliberately no default to `src/rust/target/debug/ckc`. A build
#   tree is not a pin: it changes under you, it is unversioned, and its
#   presence made every gate result quietly dependent on whatever the last
#   `cargo build` happened to leave there. Absent pin = refusal, never a
#   guess and never a build.
#
# Callers get: $CKC (path), $CKC_PIN_VERSION, $CKC_PIN_UNPINNED (0|1).
#
# shellcheck disable=SC2034
# CKC_PIN_VERSION and CKC_PIN_UNPINNED are the return values of this library:
# assigned here, read by the sourcing script's verdict line. Unused WITHIN
# this file is the correct shape for a sourced lib, not a defect.

# ck_resolve_bootstrap <root> [explicit-ckc-path]
#
# With an explicit path, the pin is BYPASSED and the run is marked unpinned —
# the caller must degrade its verdict accordingly. This exists for exactly one
# job: validating a candidate bootstrap before it is pinned. It is loud on
# purpose so an override run can never be quoted as a gate pass.
ck_resolve_bootstrap() {
  local root="$1" explicit="${2:-}"

  if [ -n "$explicit" ]; then
    CKC="$explicit"
    CKC_PIN_VERSION="(unpinned)"
    CKC_PIN_UNPINNED=1
    if [ ! -x "$CKC" ]; then
      echo "REFUSED: --ckc named $CKC, which is not an executable" >&2
      return 2
    fi
    echo "WARNING: --ckc overrides the pin in scripts/.env." >&2
    echo "  This run is UNPINNED: its result is not a gate result, because the" >&2
    echo "  emitted compiler is a function of the bootstrap's bytes and those" >&2
    echo "  bytes are unverified here. Use it to validate a candidate bootstrap," >&2
    echo "  then pin it in scripts/.env and re-run without --ckc." >&2
    return 0
  fi

  local env_file="$root/scripts/.env"
  if [ ! -f "$env_file" ]; then
    echo "REFUSED: no bootstrap pin at $env_file" >&2
    echo "  The pin names which bootstrap compiles src/cklang. Without it there" >&2
    echo "  is no answer to 'compiled by what', so there is no run." >&2
    return 2
  fi

  # Parsed, not sourced: a pin file is data. Sourcing would let it run code.
  CKC_PIN_VERSION=$(sed -n 's/^CKC_BOOTSTRAP_VERSION=//p' "$env_file" | tr -d '"'"'"' \r')
  local want_sha
  want_sha=$(sed -n 's/^CKC_BOOTSTRAP_SHA256=//p' "$env_file" | tr -d '"'"'"' \r')

  if [ -z "$CKC_PIN_VERSION" ] || [ -z "$want_sha" ]; then
    echo "REFUSED: $env_file must set both CKC_BOOTSTRAP_VERSION and CKC_BOOTSTRAP_SHA256" >&2
    echo "  version=${CKC_PIN_VERSION:-<unset>} sha256=${want_sha:-<unset>}" >&2
    return 2
  fi

  local dir="$root/bin/ckc-bootstrap-$CKC_PIN_VERSION"
  CKC="$dir/ckc"
  CKC_PIN_UNPINNED=0

  if [ ! -x "$CKC" ]; then
    echo "REFUSED: scripts/.env pins bootstrap $CKC_PIN_VERSION, but $CKC is missing or not executable" >&2
    echo "  The pinned toolchain is NOT in git — build it from the bootstrap" >&2
    echo "  repo at the commit named in scripts/.env:" >&2
    echo "      cargo build --profile bootstrap -p ckc" >&2
    echo "  then place ckc and ck_start.o in $dir." >&2
    echo "  This script never builds one, and never falls back to another." >&2
    return 2
  fi

  # The hash covers the WHOLE toolchain — every file's name and content — by
  # the same construction corpus-selfhost.sh uses over src/cklang. A crt that
  # silently differs changes the emitted binary just as surely as a different
  # compiler would, so it is inside the identity, not beside it.
  local got_sha
  got_sha=$(
    { cd -- "$dir" && find . -type f -print0 | LC_ALL=C sort -z | xargs -0 sha256sum -- ; } | sha256sum
  )
  got_sha=${got_sha%% *}
  if [ "$got_sha" != "$want_sha" ]; then
    echo "REFUSED: bootstrap $CKC_PIN_VERSION does not match its pin — declared != actual." >&2
    echo "  dir:      $dir" >&2
    echo "  declared: $want_sha" >&2
    echo "  actual:   $got_sha" >&2
    echo "  The emitted compiler is a function of these bytes, so a binary that" >&2
    echo "  is not the pinned one produces a different image under a name that" >&2
    echo "  claims it does not. Fix the file or fix the pin; never proceed." >&2
    return 2
  fi

  return 0
}
