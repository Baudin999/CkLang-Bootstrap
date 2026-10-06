#!/usr/bin/env bash
# The gate for the C# rewrite of ckc on the `rewrite` branch.
#
#   scripts/test-rewrite.sh
#
# It builds src/CkLang.slnx, runs cka over src/ against src/architecture.toml,
# holds src/CkLang.Compiler to its layer order (scripts/check-layers.sh),
# checks the parse round trip of every source file in the green examples, and
# holds each green example to its docs/examples/<name>/expect exactly as
# docs/verify.sh reads it. Any failure exits 1 and names what failed.
#
# GREEN_EXAMPLES only grows: an example joins in the commit that makes it pass.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/.." && pwd)"

GREEN_EXAMPLES=(
    with_mut_local
)

CKC="$root/src/CkLang.CLI/bin/Debug/net10.0/ckc"
STDLIB="$root/tests/corpus/stdlib"

# Without its contract cka falls back to a built-in default and can report
# green against rules nobody chose, so a missing contract stops the gate.
[[ -f "$root/src/architecture.toml" ]] ||
    { echo "test-rewrite: no src/architecture.toml, the contract cka gates against" >&2; exit 1; }

# shellcheck source=lib/rotate-cpus.sh
. "$here/lib/rotate-cpus.sh"
refuse_if_bad_cpus_online "test-rewrite" || exit $?
compute_rotating_mask # sets cpu_list and takes the build lock
run() { taskset -c "$cpu_list" "$@"; }

failures=0
fail() {
    echo "FAIL  $*" >&2
    failures=$((failures + 1))
}

echo "== build"
CK_CPU_LIST="$cpu_list" "$here/dotnet-guard.sh" build "$root/src/CkLang.slnx" -warnaserror -v:q -nologo ||
    { echo "test-rewrite: the build is red" >&2; exit 1; }
[[ -x "$CKC" ]] || { echo "test-rewrite: no ckc at $CKC after the build" >&2; exit 1; }

echo "== cka"
(cd "$root/src" && run cka --terse) || fail "cka: the architecture contract does not hold"

echo "== layers"
"$here/check-layers.sh" || fail "layers: a layer names a later layer"

echo "== round trip"
for name in "${GREEN_EXAMPLES[@]}"; do
    for file in "$root/docs/examples/$name"/*.ck; do
        run "$CKC" roundtrip "$file" || fail "$name: $(basename "$file") does not round-trip"
    done
done

echo "== examples"
for name in "${GREEN_EXAMPLES[@]}"; do
    dir="$root/docs/examples/$name"
    while IFS= read -r line; do
        case "$line" in '' | '#'*) continue ;; esac
        verb="${line%% *}"
        want="${line#* }"
        out="$(run "$CKC" "$verb" "$dir" --stdlib "$STDLIB" 2>&1)" || true
        if [[ "$want" == clean ]]; then
            want="is clean"
        fi
        if [[ "$out" == *"$want"* ]]; then
            echo "ok    $name: $verb $want"
        else
            fail "$name: \`$verb\` output does not contain \`$want\`:"
            echo "$out" | head -6 | sed 's/^/      /' >&2
        fi
    done <"$dir/expect"
done

echo
if [[ "$failures" -gt 0 ]]; then
    echo "test-rewrite: $failures failure(s)" >&2
    exit 1
fi
echo "test-rewrite: green"
