#!/usr/bin/env bash
# Install the C# compiler as this user's `ckc`.
#
#   scripts/deploy-local.sh
#
# It publishes src/CkLang.CLI in Release into ~/.local/libexec/ckc-cs, deletes
# everything of the old Rust compiler, and writes the launcher ~/.local/bin/ckc.
# Nothing of the old compiler survives: no backup, no fallback.
#
# This is the user's own script for his own terminal. It does not go through
# scripts/dotnet-guard.sh and takes no build slot, by his decision. Agents never
# run it.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/.." && pwd)"

libexec="$HOME/.local/libexec"
install_dir="$libexec/ckc-cs"
launcher="$HOME/.local/bin/ckc"

echo "== publish"
rm -rf "$install_dir"
dotnet publish "$root/src/CkLang.CLI" -c Release -o "$install_dir" -nologo -v:q
[[ -x "$install_dir/ckc" ]] || { echo "deploy-local.sh: no ckc at $install_dir/ckc after the publish" >&2; exit 1; }

echo "== old compiler"
# The old install left the binary, the launcher, the crt object and the runtime
# staticlib. The C# compiler ships its own ck_start.s inside ckc-cs.
rm -f "$libexec/ckc" "$libexec/ck_start.o" "$libexec/libck_rt.a" "$launcher"

echo "== launcher"
mkdir -p "$(dirname "$launcher")"
# The C# CLI requires --stdlib, so the launcher adds the repo's stdlib unless
# the caller names one. The repo path is baked in from this script's location.
cat >"$launcher" <<LAUNCHER
#!/usr/bin/env bash
for arg in "\$@"; do
    [[ "\$arg" == --stdlib ]] && exec "$install_dir/ckc" "\$@"
done
exec "$install_dir/ckc" "\$@" --stdlib "$root/tests/stdlib"
LAUNCHER
chmod +x "$launcher"

echo
echo "installed: $launcher -> $install_dir/ckc (stdlib $root/tests/stdlib)"
echo "try: ckc run tests/corpus/fib"
