#!/usr/bin/env bash
# The gate for ckc, the C# bootstrap compiler.
#
#   scripts/test.sh
#
# It builds src/CkLang.slnx, holds src/CkLang.Compiler to its layer order (scripts/check-layers.sh), holds each concept
# to its one owner (scripts/check-owners.sh), checks the parse round trip of every stdlib unit and of every page of a
# compiler test that checks clean, holds every compiler test to its expectations, runs every `test fn` of every program
# of tests/corpus, runs each of them with `ckc run` and holds its exit status to the Int its main pins and its stdout to
# the lines it pins, and builds every program of tests/corpus and tests/examples and holds its HIR to the invariants. A
# compiler test is a `.cktest` file anywhere under tests/cktest, in the format tests/cktest/README.md defines. Every one
# of them must pass, and every program must build: a test or a program the compiler does not deliver yet waits in
# tests/cktest_parked, tests/corpus_parked or tests/examples_parked, which the gate does not run. Any failure exits 1
# and names what failed.
#
# The compiler tests and the corpus's tests and runs go in one throwaway container of scripts/cktest.Dockerfile, so the
# test programs' memory, linking and execution stay off the host. Without docker or the image the gate refuses: no test
# runs on the host.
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

echo "== layers"
"$here/check-layers.sh" || fail "layers: a layer names a later layer"

echo "== owners"
"$here/check-owners.sh" || fail "owners: a concept is implemented outside its one owner"

echo "== round trip"
# Every stdlib unit prints back to its exact bytes through the one parser.
for file in "$STDLIB"/*; do
    run "$CKC" roundtrip "$file" --stdlib "$STDLIB" || fail "stdlib: $(basename "$file") does not round-trip"
done

echo "== tests"
# `ckc test` reads every compiler test in memory and holds it to its
# expectations, and runs each `test fn` of every corpus program as a run of its
# own, in one process, against a stdlib it parses once. Then `ckc run` runs each
# corpus program from main, and its exit status and its stdout, in base64, are
# marked by the program's name.
# It runs in one container: no network, a read-only root and read-only mounts,
# its scratch in a tmpfs that may execute the binaries it links. dockerd starts
# the container, so taskset does not reach it; --cpuset-cpus keeps it on the
# gate's CPUs. The container marks its start, ckc test's exit and the last run's
# on /proc/uptime, the clock it shares with the host, so start, tests, runs and
# teardown are timed apart.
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
        dotnet /ckc/ckc.dll test /tests/cktest /tests/corpus/*/ --stdlib /tests/stdlib 2>&1
        status=$?
        echo "@@ $(cut -d" " -f1 /proc/uptime)"
        for dir in /tests/corpus/*/; do
            dotnet /ckc/ckc.dll run "$dir" --stdlib /tests/stdlib >/tmp/stdout 2>/dev/null
            echo "@run $(basename "$dir") $?"
            echo "@out $(basename "$dir") $(base64 -w0 /tmp/stdout)"
        done
        echo "@@ $(cut -d" " -f1 /proc/uptime)"
        exit $status')" || status=$?
ended="$(uptime_now)"
# Every failure prints, each with its detail.
grep -vE '^(@@ |@run |@out |ok    )' <<<"$out" || true
read -r -a marks <<<"$(grep '^@@ ' <<<"$out" | cut -d' ' -f2- | paste -sd' ')"
if [[ "${#marks[@]}" -ne 4 ]]; then
    fail "tests: the container did not run ckc test, status $status"
else
    echo "tests: CPUs ${marks[1]}, container start $(ms "$started" "${marks[0]}") ms," \
        "tests $(ms "${marks[0]}" "${marks[2]}") ms, runs $(ms "${marks[2]}" "${marks[3]}") ms," \
        "teardown $(ms "${marks[3]}" "$ended") ms"
    [[ "$(cpus "${marks[1]}")" == "$(cpus "$cpu_list")" ]] ||
        fail "tests: the container may run on CPUs ${marks[1]}, not $cpu_list"
    # The summary reads N passed, 0 failed: every test passed.
    if summary="$(grep -E '^tests: [0-9]+ passed, [0-9]+ failed$' <<<"$out")"; then
        read -r passed failed <<<"$(awk '{ print $2, $4 }' <<<"$summary")"
        [[ "$failed" == 0 && "$status" -eq 0 ]] ||
            fail "tests: $passed passed, $failed failed, status $status"
    else
        fail "tests: ckc test stopped before its summary, status $status"
    fi
fi

echo "== runs"
# `ckc run` hands the Int main returns to exit_group, which keeps its low 8 bits
# as the run's exit status. Each corpus program pins that Int in its Main.ck,
# one line `// returns: <Int>` after the comment that derives it from the
# language's rules, never from a run; the run above must exit with its low 8
# bits. It pins each line it writes on stdout the same way, in order, one line
# `// prints: <line>` each, and the run's stdout must be exactly those lines,
# each ended by a line break: a program that pins none writes nothing.
ran=0
for dir in "$root"/tests/corpus/*/; do
    name="$(basename "$dir")"
    mapfile -t pins < <(grep -E '^// returns: -?[0-9]+$' "$dir/Main.ck" || true)
    if [[ "${#pins[@]}" -ne 1 ]]; then
        fail "runs: $name/Main.ck pins main's Int in ${#pins[@]} \`// returns:\` lines, not one"
        continue
    fi

    pin="${pins[0]#// returns: }"
    want=$((pin & 255))
    got="$(grep "^@run $name " <<<"$out" | cut -d' ' -f3)"
    if [[ "$got" != "$want" ]]; then
        fail "runs: $name exits ${got:-nothing}, not $want, the low 8 bits of the $pin main returns"
        continue
    fi

    printed="$(grep -E '^// prints:( |$)' "$dir/Main.ck" | sed -E 's|^// prints: ?||' | awk '{ printf "%s\n", $0 }' | base64 -w0 || true)"
    wrote="$(grep "^@out $name " <<<"$out" | cut -d' ' -f3)"
    if [[ "$wrote" != "$printed" ]]; then
        fail "runs: $name writes $(base64 -d <<<"$wrote" | od -An -c | tr -s ' ' | head -c 200) on stdout, not the lines its \`// prints:\` lines pin"
        continue
    fi

    ran=$((ran + 1))
done
echo "runs: $ran exited with the low 8 bits of main's Int and wrote the lines they pin"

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
