#!/usr/bin/env bash
# The gate for ckc, the C# bootstrap compiler.
#
#   scripts/test.sh
#
# It builds src/CkLang.slnx, runs the unit tests of src/CkLang.Tests, holds src/CkLang.Compiler to its layer order
# (scripts/check-layers.sh), holds each concept to its one owner
# (scripts/check-owners.sh),
# checks the parse round trip of every stdlib unit and of every page of a
# compiler test that checks clean, holds every compiler test to its
# expectations, and builds every program of tests/corpus and tests/examples and
# holds its HIR to the invariants. A compiler test is a `.cktest` file anywhere
# under tests/cktest, in the format tests/cktest/README.md defines. Every one of
# them must pass, and every program must build: a test or a program the
# compiler does not deliver yet waits in tests/cktest_parked,
# tests/corpus_parked or tests/examples_parked, which the gate does not run.
# Any failure exits 1 and names what failed.
#
# The compiler tests run in one throwaway container of scripts/cktest.Dockerfile,
# so the test programs' memory, linking and execution stay off the host. Without
# docker or the image the gate refuses: the compiler tests never run on the host.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/.." && pwd)"

CKC="$root/src/CkLang.CLI/bin/Debug/net10.0/ckc"
STDLIB="$root/tests/stdlib"

# shellcheck source=lib/rotate-cpus.sh
. "$here/lib/rotate-cpus.sh"
refuse_if_bad_cpus_online "test.sh" || exit $?
compute_rotating_mask # sets cpu_list and takes the build lock
run() { taskset -c "$cpu_list" "$@"; }

# The image is tagged with its Dockerfile's hash: built once, and again only
# when the Dockerfile changes.
IMAGE="ckc-cktest:$(sha256sum "$here/cktest.Dockerfile" | cut -c1-12)"
docker image inspect "$IMAGE" >/dev/null 2>&1 ||
    run docker build -q -t "$IMAGE" -f "$here/cktest.Dockerfile" "$here" >/dev/null ||
    { echo "test.sh: REFUSING, no docker or no image $IMAGE; the compiler tests never run on the host" >&2; exit 1; }

scratch="$(mktemp -d)"
trap 'rm -rf "$scratch"' EXIT

failures=0
fail() {
    echo "FAIL  $*" >&2
    failures=$((failures + 1))
}

echo "== build"
CK_CPU_LIST="$cpu_list" "$here/dotnet-guard.sh" build "$root/src/CkLang.slnx" -warnaserror -v:q -nologo ||
    { echo "test.sh: the build is red" >&2; exit 1; }
[[ -x "$CKC" ]] || { echo "test.sh: no ckc at $CKC after the build" >&2; exit 1; }

echo "== unit tests"
# The phase report's shape, on a fake clock. Nothing here links or runs a program.
CK_CPU_LIST="$cpu_list" "$here/dotnet-guard.sh" run --project "$root/src/CkLang.Tests" --no-build ||
    fail "unit tests: src/CkLang.Tests failed"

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
# expectations in one process, against a stdlib it parses once. It runs in one
# container: no network, a read-only root and read-only mounts, its scratch in
# a tmpfs that may execute the binaries it links. dockerd starts the container,
# so taskset does not reach it; --cpuset-cpus keeps it on the gate's CPUs. The
# container marks its start and ckc's exit on /proc/uptime, the clock it shares
# with the host, so start, tests and teardown are timed apart.
uptime_now() { cut -d' ' -f1 /proc/uptime; }
cpus() { tr , '\n' <<<"$1" | awk -F- '{ for (c = $1; c <= ($2 == "" ? $1 : $2); c++) print c }' | sort -n | paste -sd,; }
ms() { awk -v a="$1" -v b="$2" 'BEGIN { printf "%d", (b - a) * 1000 }'; }
started="$(uptime_now)"
status=0
out="$(docker run --rm --network none --read-only --cpuset-cpus "$cpu_list" \
    --memory 2g --pids-limit 256 --user "$(id -u):$(id -g)" \
    --tmpfs /tmp:rw,exec,size=256m --tmpfs /dev/shm:rw,exec,size=256m \
    -e DOTNET_EnableDiagnostics=0 \
    -v "$(dirname "$CKC"):/ckc:ro" -v "$root/tests:/tests:ro" "$IMAGE" \
    sh -c 'echo "@@ $(cut -d" " -f1 /proc/uptime) $(grep Cpus_allowed_list /proc/self/status | cut -f2)"
        dotnet /ckc/ckc.dll test /tests/cktest --stdlib /tests/stdlib 2>&1
        status=$?
        echo "@@ $(cut -d" " -f1 /proc/uptime)"
        exit $status')" || status=$?
ended="$(uptime_now)"
# Every failure prints, each with its detail.
grep -vE '^(@@ |ok    )' <<<"$out" || true
read -r -a marks <<<"$(grep '^@@ ' <<<"$out" | cut -d' ' -f2- | paste -sd' ')"
if [[ "${#marks[@]}" -ne 3 ]]; then
    fail "compiler tests: the container did not run ckc test, status $status"
else
    echo "compiler tests: CPUs ${marks[1]}, container start $(ms "$started" "${marks[0]}") ms," \
        "tests $(ms "${marks[0]}" "${marks[2]}") ms, teardown $(ms "${marks[2]}" "$ended") ms"
    [[ "$(cpus "${marks[1]}")" == "$(cpus "$cpu_list")" ]] ||
        fail "compiler tests: the container may run on CPUs ${marks[1]}, not $cpu_list"
    # The summary reads N of N: every compiler test passed.
    if summary="$(grep -E '^ckc test: [0-9]+ of [0-9]+ passed$' <<<"$out")"; then
        read -r passed total <<<"$(awk '{ print $3, $5 }' <<<"$summary")"
        [[ "$passed" == "$total" && "$status" -eq 0 ]] ||
            fail "compiler tests: $passed of $total passed, status $status"
    else
        fail "compiler tests: ckc test stopped before its summary, status $status"
    fi
fi

echo "== programs"
# Every program of tests/corpus and tests/examples builds through the whole
# pipeline to a binary, and its HIR holds the invariants every compiler test
# holds (`ckc invariants`). A refusal fails, as a crash does: a program the
# compiler does not build yet waits in tests/corpus_parked or
# tests/examples_parked.
built=0
for dir in "$root"/tests/corpus/*/ "$root"/tests/examples/*/; do
    [[ -d "$dir" ]] || continue
    name="$(basename "$(dirname "$dir")")/$(basename "$dir")"
    status=0
    refusal="$(run "$CKC" build "$dir" --stdlib "$STDLIB" -o "$scratch/program" 2>&1 >/dev/null)" || status=$?
    if [[ "$status" -ne 0 ]]; then
        fail "programs: $name does not build, status $status: ${refusal%%$'\n'*}"
        continue
    fi
    built=$((built + 1))
    run "$CKC" invariants "$dir" --stdlib "$STDLIB" || fail "programs: $name breaks an invariant"
done
echo "programs: $built built and held to the invariants"

echo
if [[ "$failures" -gt 0 ]]; then
    echo "test.sh: $failures failure(s)" >&2
    exit 1
fi
echo "test.sh: green"
