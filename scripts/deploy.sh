#!/usr/bin/env bash
#
# deploy.sh — install the CkLang bootstrap compiler as `ckc` on $PATH.
#
# It installs the real compiler binary under ~/.local/libexec and a thin `ckc`
# launcher under ~/.local/bin. The launcher defaults the stdlib root to the live
# repo copy (tests/corpus/stdlib — the freestanding CkLang stdlib, THE stdlib
# since FS8), so `ckc run <app>` "just works" from anywhere without --stdlib or
# a shell-rc edit. Override per-invocation with `--stdlib <path>` or by
# exporting $CK_STDLIB.
#
# It does NOT touch your existing ~/.local/bin/ck (the interactive ck* menu):
# the compiler is deployed under the distinct name `ckc` (the crate's own name).
#
# Usage:
#   ./scripts/deploy.sh            # release build (default — the deployed artifact)
#   ./scripts/deploy.sh debug      # debug build (fast; for quick iteration)
#
# Re-run after changing the compiler. The stdlib is referenced live (not copied),
# so stdlib edits take effect with no redeploy.

set -euo pipefail

profile="${1:-release}"
case "$profile" in
  release|debug) ;;
  *) echo "deploy.sh: unknown profile '$profile' (use 'release' or 'debug')" >&2; exit 2 ;;
esac

# Repo root = parent of this script's directory; resolve symlinks for safety.
script_dir="$(cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")" && pwd)"
repo_root="$(cd "$script_dir/.." && pwd)"
stdlib_root="$repo_root/tests/corpus/stdlib"

if [ ! -d "$stdlib_root" ]; then
  echo "deploy.sh: stdlib not found at $stdlib_root" >&2
  exit 1
fi

bin_dir="$HOME/.local/bin"
libexec_dir="$HOME/.local/libexec"
launcher="$bin_dir/ckc"
installed_bin="$libexec_dir/ckc"

# Build the driver (`ckc`). Every compiled program links freestanding against
# the crt object (ck_start.o) — no libc, no staticlib (the `ck_rt` floor died
# at FS8) — which ck_driver's build.rs assembles into the profile target dir
# and link::find_crt locates *next to the compiler binary*.
echo ">> building ckc ($profile)…"
flags=""
[ "$profile" = release ] && flags="--release"
( cd "$repo_root/src/rust" && cargo build $flags -p ckc )
target_dir="$repo_root/src/rust/target/$profile"
artifact="$target_dir/ckc"
crt_object="$target_dir/ck_start.o"

if [ ! -f "$crt_object" ]; then
  echo "deploy.sh: freestanding crt not found at $crt_object" >&2
  exit 1
fi

mkdir -p "$bin_dir" "$libexec_dir"

# Real compiler binary + the freestanding crt it links against, side by side
# and kept out of ~/.local/bin so only the launcher is on PATH.
install -m 755 "$artifact" "$installed_bin"
install -m 644 "$crt_object" "$libexec_dir/ck_start.o"

# Thin launcher on PATH. Defaults CK_STDLIB to the live repo stdlib (caller's
# CK_STDLIB / --stdlib still win). Distinct name `ckc` — never clobbers `ck`.
cat > "$launcher" <<EOF
#!/usr/bin/env bash
# CkLang bootstrap compiler launcher — installed by scripts/deploy.sh.
# Defaults the stdlib to the repo copy; override with --stdlib <path> or \$CK_STDLIB.
export CK_STDLIB="\${CK_STDLIB:-$stdlib_root}"
exec "$installed_bin" "\$@"
EOF
chmod 755 "$launcher"

echo ">> installed $launcher  ->  $installed_bin"
echo ">> freestanding crt: $libexec_dir/ck_start.o"
echo ">> stdlib default: $stdlib_root"
if ! printf '%s' ":$PATH:" | grep -q ":$bin_dir:"; then
  echo ">> NOTE: $bin_dir is not on \$PATH — add it to run \`ckc\` by name."
fi
echo ">> try:  ckc run $repo_root/tests/corpus/helloWorld"
