#!/usr/bin/env bash
# Install the C# compiler as this user's `ckc`, compiled with Native AOT.
#
#   scripts/deploy-local-aot.sh
#
# The twin of deploy-local.sh: the same install place, the same launcher, the same
# removal of the old Rust compiler. The last of the two scripts run wins. This one
# publishes src/CkLang.CLI for linux-x64 with Native AOT, asked for on the command
# line so the csproj and the normal build stay as they are.
#
# This is the user's own script for his own terminal. It does not go through
# scripts/dotnet-guard.sh and takes no build slot, by his decision. Agents never
# run it.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/.." && pwd)"

# shellcheck source=lib/install-ckc.sh
. "$here/lib/install-ckc.sh"
install_dir="$libexec/ckc-cs"

echo "== publish (Native AOT)"
rm -rf "$install_dir"
dotnet publish "$root/src/CkLang.CLI" -c Release -r linux-x64 -p:PublishAot=true -o "$install_dir" -nologo -v:q
[[ -x "$install_dir/ckc" ]] || { echo "deploy-local-aot.sh: no ckc at $install_dir/ckc after the publish" >&2; exit 1; }

echo "== old compiler"
remove_old_compiler

echo "== launcher"
write_launcher "$install_dir" "$root"

echo
echo "installed: $launcher -> $install_dir/ckc, Native AOT (stdlib $root/tests/stdlib)"
echo "try: ckc run tests/corpus/fib"
