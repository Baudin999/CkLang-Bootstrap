#!/usr/bin/env bash
# The gate for the C# rewrite of ckc on the `rewrite` branch.
#
#   scripts/test.sh
#
# It builds src/CkLang.slnx, runs cka over src/ against src/architecture.toml,
# holds src/CkLang.Compiler to its layer order (scripts/check-layers.sh),
# holds each concept to its one owner (scripts/check-owners.sh),
# checks the parse round trip of every stdlib unit and of every page of a
# compiler test that checks clean, and holds every compiler test to its
# expectations. A compiler test is a `.cktest` file anywhere under
# tests/cktest, in the format tests/cktest/README.md defines. Every one of them
# must pass. Any failure exits 1 and names what failed.
#
# The apps in tests/examples are not gated: none of them checks clean today.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/.." && pwd)"

CKC="$root/src/CkLang.CLI/bin/Debug/net10.0/ckc"
STDLIB="$root/tests/stdlib"

# Without its contract cka falls back to a built-in default and can report
# green against rules nobody chose, so a missing contract stops the gate.
[[ -f "$root/src/architecture.toml" ]] ||
    { echo "test.sh: no src/architecture.toml, the contract cka gates against" >&2; exit 1; }

# shellcheck source=lib/rotate-cpus.sh
. "$here/lib/rotate-cpus.sh"
refuse_if_bad_cpus_online "test.sh" || exit $?
compute_rotating_mask # sets cpu_list and takes the build lock
run() { taskset -c "$cpu_list" "$@"; }

CKTESTS="$root/tests/cktest"

failures=0
fail() {
    echo "FAIL  $*" >&2
    failures=$((failures + 1))
}

echo "== build"
CK_CPU_LIST="$cpu_list" "$here/dotnet-guard.sh" build "$root/src/CkLang.slnx" -warnaserror -v:q -nologo ||
    { echo "test.sh: the build is red" >&2; exit 1; }
[[ -x "$CKC" ]] || { echo "test.sh: no ckc at $CKC after the build" >&2; exit 1; }

echo "== cka"
(cd "$root/src" && run cka --terse) || fail "cka: the architecture contract does not hold"

echo "== layers"
"$here/check-layers.sh" || fail "layers: a layer names a later layer"

echo "== owners"
"$here/check-owners.sh" || fail "owners: a concept is implemented outside its one owner"

echo "== round trip"
# Every stdlib unit prints back to its exact bytes through the one parser.
for file in "$STDLIB"/*; do
    run "$CKC" roundtrip "$file" --stdlib "$STDLIB" || fail "stdlib: $(basename "$file") does not round-trip"
done

echo "== compiler tests"
# `ckc test` reads every compiler test in memory and holds it to its
# expectations in one process, against a stdlib it parses once.
run "$CKC" test "$CKTESTS" --stdlib "$STDLIB" || fail "compiler tests: a compiler test does not hold"

echo
if [[ "$failures" -gt 0 ]]; then
    echo "test.sh: $failures failure(s)" >&2
    exit 1
fi
echo "test.sh: green"
