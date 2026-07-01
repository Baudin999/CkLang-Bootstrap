#!/usr/bin/env bash
#
# deploy.sh — install the CkLang bootstrap compiler as `ckc` on $PATH.
#
# It installs the real compiler binary under ~/.local/libexec and a thin `ckc`
# launcher under ~/.local/bin. The launcher defaults the stdlib root to the live
# repo copy (tests/corpus/stdlib_old — the old `ck_rt`/libc link mode's stdlib
# during the freestanding migration, stdlib.md §8), so `ckc run <app>` "just works" from anywhere
# without --stdlib or a shell-rc edit. Override per-invocation with `--stdlib
# <path>` or by exporting $CK_STDLIB.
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
stdlib_root="$repo_root/tests/corpus/stdlib_old"

if [ ! -d "$stdlib_root" ]; then
  echo "deploy.sh: stdlib not found at $stdlib_root" >&2
  exit 1
fi

bin_dir="$HOME/.local/bin"
libexec_dir="$HOME/.local/libexec"
launcher="$bin_dir/ckc"
installed_bin="$libexec_dir/ckc"
installed_floor="$libexec_dir/libck_rt.a"

# Build both the driver (`ckc`) and the floor staticlib (`ck_rt` emits
# libck_rt.a). The compiler links every compiled program against libck_rt.a,
# which it locates *next to its own binary* (link::find_floor_lib), so the
# staticlib must be installed alongside the launcher's target.
echo ">> building ckc + ck_rt floor ($profile)…"
flags=""
[ "$profile" = release ] && flags="--release"
( cd "$repo_root/src/rust" && cargo build $flags -p ckc -p ck_rt )
target_dir="$repo_root/src/rust/target/$profile"
artifact="$target_dir/ckc"
floor_lib="$target_dir/libck_rt.a"
# The freestanding crt (ck_start.o), assembled by ck_driver's build.rs into the
# profile target dir. The FS1 `fn main` link uses it instead of libck_rt.a
# (stdlib.md §6.1); find_crt locates it next to the launcher target like the
# floor lib. Deployed alongside libck_rt.a in ~/.local/libexec.
crt_object="$target_dir/ck_start.o"

if [ ! -f "$floor_lib" ]; then
  echo "deploy.sh: floor staticlib not found at $floor_lib" >&2
  exit 1
fi

if [ ! -f "$crt_object" ]; then
  echo "deploy.sh: freestanding crt not found at $crt_object" >&2
  exit 1
fi

mkdir -p "$bin_dir" "$libexec_dir"

# Real compiler binary + the floor staticlib it links against, side by side and
# kept out of ~/.local/bin so only the launcher is on PATH.
install -m 755 "$artifact" "$installed_bin"
install -m 644 "$floor_lib" "$installed_floor"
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
echo ">> floor lib:     $installed_floor"
echo ">> freestanding crt: $libexec_dir/ck_start.o"
echo ">> stdlib default: $stdlib_root"
if ! printf '%s' ":$PATH:" | grep -q ":$bin_dir:"; then
  echo ">> NOTE: $bin_dir is not on \$PATH — add it to run \`ckc\` by name."
fi
echo ">> try:  ckc run $repo_root/tests/corpus/helloWorld"
