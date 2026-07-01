#!/usr/bin/env bash
#
# clean.sh — remove CkLang *run* artifacts: the per-container work dirs the
# compiler drops binaries into, and the host-side `ckc` containers it runs them
# in. Each run leaves /tmp/ck-work/<container>/ (binary + object + meta.stream)
# and a long-lived `--rm` container; neither is auto-collected today.
#
# It does NOT touch: the deployed `ckc` (~/.local/bin, ~/.local/libexec), your
# unrelated `ck` interactive menu, your source tree, or git state. Pass --build
# to also `cargo clean` the Rust target (forces a full recompile next time).
#
# Usage:
#   ./scripts/clean.sh            # remove ckc containers + /tmp/ck-work/*
#   ./scripts/clean.sh --build    # the above, plus `cargo clean`

set -euo pipefail

work_root="/tmp/ck-work"
do_build=0
for arg in "$@"; do
  case "$arg" in
    --build) do_build=1 ;;
    -h|--help) echo "usage: ./scripts/clean.sh [--build]"; exit 0 ;;
    *) echo "clean.sh: unknown arg '$arg' (try --build or --help)" >&2; exit 2 ;;
  esac
done

# 1. Remove the containers this project created: the default CLI container `ckc`,
#    the shared test container `ck-test` (which the `cargo test` container gates
#    all reuse — it persists across the suite by design and is torn down here),
#    plus any legacy per-run containers still named after a <work_root>/<name>
#    subdir (older builds mapped each subdir to its own container). So we only
#    ever touch our own containers, never an unrelated one.
names=("ckc" "ck-test")
if [ -d "$work_root" ]; then
  for d in "$work_root"/*/; do
    [ -d "$d" ] || continue
    names+=("$(basename "$d")")
  done
fi

if command -v docker >/dev/null 2>&1; then
  # `docker rm -f` is lenient about missing containers, so check what actually
  # exists first and only remove/report those — no phantom "removed" lines.
  existing="$(docker ps -a --format '{{.Names}}' 2>/dev/null || true)"
  removed=0
  while IFS= read -r n; do
    [ -n "$n" ] || continue
    printf '%s\n' "$existing" | grep -qxF "$n" || continue
    if docker rm -f "$n" >/dev/null 2>&1; then
      echo "  removed container: $n"
      removed=$((removed + 1))
    fi
  done < <(printf '%s\n' "${names[@]}" | sort -u)
  [ "$removed" -eq 0 ] && echo "  no ckc containers to remove"
else
  echo "  docker not found — skipping container cleanup"
fi

# 2. Remove the host work dirs (compiled binaries, objects, meta streams).
if [ -d "$work_root" ]; then
  rm -rf "${work_root:?}"
  echo "  removed $work_root/"
else
  echo "  $work_root/ absent — nothing to remove"
fi

# 3. Optional: cargo build artifacts (the Rust target dir).
if [ "$do_build" -eq 1 ]; then
  script_dir="$(cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")" && pwd)"
  repo_root="$(cd "$script_dir/.." && pwd)"
  echo ">> cargo clean (src/rust/target)…"
  ( cd "$repo_root/src/rust" && cargo clean )
fi

echo "done."
