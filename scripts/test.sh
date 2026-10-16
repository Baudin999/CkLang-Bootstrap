#!/usr/bin/env bash
# The gate for the C# rewrite of ckc on the `rewrite` branch.
#
#   scripts/test.sh
#
# It builds src/CkLang.slnx, runs cka over src/ against src/architecture.toml,
# holds src/CkLang.Compiler to its layer order (scripts/check-layers.sh),
# holds each concept to its one owner (scripts/check-owners.sh),
# checks the parse round trip of every stdlib unit and of every page of a
# compiler test that checks clean, builds the HIR of every program in
# tests/corpus and tests/examples that parses and holds it to the invariants,
# and holds every compiler test to its expectations. A compiler test is a `.cktest` file anywhere under
# tests/cktest, in the format tests/cktest/README.md defines. Every one of them
# must pass. Any failure exits 1 and names what failed.
#
# The compiler tests run in one throwaway container of scripts/cktest.Dockerfile,
# so the test programs' memory, linking and execution stay off the host. Without
# docker or the image the gate refuses: the compiler tests never run on the host.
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

# The image is tagged with its Dockerfile's hash: built once, and again only
# when the Dockerfile changes.
IMAGE="ckc-cktest:$(sha256sum "$here/cktest.Dockerfile" | cut -c1-12)"
docker image inspect "$IMAGE" >/dev/null 2>&1 ||
    run docker build -q -t "$IMAGE" -f "$here/cktest.Dockerfile" "$here" >/dev/null ||
    { echo "test.sh: REFUSING, no docker or no image $IMAGE; the compiler tests never run on the host" >&2; exit 1; }

CKTESTS="$root/tests/cktest"
NOT_PORTED="$root/tests/not-ported.txt"
ratchet_scratch="$(mktemp -d)"
trap 'rm -rf "$ratchet_scratch"' EXIT
ratchet_passed="$ratchet_scratch/passed"
ratchet_failed="$ratchet_scratch/failed"
: >"$ratchet_passed"
: >"$ratchet_failed"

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

echo "== hir"
# Every compile builds its own HIR of the stdlib's units and its project, each
# compiler test's below included. The programs of tests/corpus and
# tests/examples are built here, and each that builds is held to the invariants
# every compiler test holds (`ckc invariants`). A refusal is the parser's, or the
# builder's of a leaf attribute that is no literal, and a program refused has no
# HIR; any other exit is a defect of the builder. The leg counts what it held.
held=0
refused=0
for dir in "$root"/tests/corpus/*/ "$root"/tests/examples/*/; do
    [[ -d "$dir" ]] || continue
    status=0
    refusal="$(run "$CKC" hir "$dir" --stdlib "$STDLIB" 2>&1 >/dev/null)" || status=$?
    case "$status" in
        0) held=$((held + 1))
            run "$CKC" invariants "$dir" --stdlib "$STDLIB" || fail "invariants: $(basename "$dir") breaks an invariant" ;;
        1) refused=$((refused + 1))
            echo "hir: $(basename "$dir") is refused, so it has no HIR: ${refusal%%$'\n'*}" ;;
        *) fail "hir: $(basename "$dir") crashed the builder, status $status: ${refusal%%$'\n'*}" ;;
    esac
done
echo "hir: $held program(s) built and held to the invariants, $refused refused"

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
# Only the failures the ratchet below does not expect print, each with its detail.
awk -v listed="$(cat "$NOT_PORTED" 2>/dev/null)" '
    BEGIN { n = split(listed, names, "\n"); for (i = 1; i <= n; i++) skip[names[i]] = 1 }
    /^@@ / || /^ok    / { show = 0; next }
    /^FAIL  / { name = $2; sub(/:$/, "", name); show = !(("cktest/" name) in skip) }
    /^      / { if (show) print; next }
    { if (!/^FAIL  / || show) print }' <<<"$out"
read -r -a marks <<<"$(grep '^@@ ' <<<"$out" | cut -d' ' -f2- | paste -sd' ')"
if [[ "${#marks[@]}" -ne 3 ]]; then
    fail "compiler tests: the container did not run ckc test, status $status"
else
    echo "compiler tests: CPUs ${marks[1]}, container start $(ms "$started" "${marks[0]}") ms," \
        "tests $(ms "${marks[0]}" "${marks[2]}") ms, teardown $(ms "${marks[2]}" "$ended") ms"
    [[ "$(cpus "${marks[1]}")" == "$(cpus "$cpu_list")" ]] ||
        fail "compiler tests: the container may run on CPUs ${marks[1]}, not $cpu_list"
    grep -qE '^ckc test: [0-9]+ of [0-9]+ passed$' <<<"$out" ||
        fail "compiler tests: ckc test stopped before its summary, status $status"
    grep -E '^ok    ' <<<"$out" | awk '{ print "cktest/" $2 }' >>"$ratchet_passed"
    grep -E '^FAIL  ' <<<"$out" | awk '{ name = $2; sub(/:$/, "", name); print "cktest/" name }' >>"$ratchet_failed"
fi

echo "== not ported"
# The one allow-list of the back end's rebuild: tests/not-ported.txt names, one per line and sorted, every compiler
# test and every program of tests/corpus and tests/examples that the HIR -> MIR -> LIR -> x86 path cannot compile
# yet. A test not on the list must pass, a test on the list must still fail, and every name on the list is on the lists
# at 964f716b, HEAD and HEAD~. When it is empty, the file and this leg are deleted.
for dir in "$root"/tests/corpus/*/ "$root"/tests/examples/*/; do
    [[ -d "$dir" ]] || continue
    name="$(basename "$(dirname "$dir")")/$(basename "$dir")"
    if run "$CKC" build "$dir" --stdlib "$STDLIB" -o "$ratchet_scratch/program" >/dev/null 2>&1; then
        echo "$name" >>"$ratchet_passed"
    else
        echo "$name" >>"$ratchet_failed"
    fi
done
[[ -f "$NOT_PORTED" ]] || fail "not ported: no $NOT_PORTED; once it is empty this leg goes with it"
sort -u "$ratchet_failed" -o "$ratchet_failed"
sort -u "$ratchet_passed" -o "$ratchet_passed"
if [[ -f "$NOT_PORTED" ]]; then
    [[ -s "$NOT_PORTED" ]] || fail "not ported: the list is empty; delete it and this leg"
    sort -c -u "$NOT_PORTED" 2>/dev/null || fail "not ported: the list is not sorted with one name per line"
    while IFS= read -r name; do
        fail "not ported: $name fails and is not on the list"
    done < <(comm -23 "$ratchet_failed" <(sort -u "$NOT_PORTED"))
    while IFS= read -r name; do
        fail "not ported: $name passes now; delete it from the list"
    done < <(comm -12 "$ratchet_passed" <(sort -u "$NOT_PORTED"))
    while IFS= read -r name; do
        fail "not ported: $name is on the list but names no test"
    done < <(comm -23 <(sort -u "$NOT_PORTED") <(sort -u "$ratchet_passed" "$ratchet_failed"))
    # The list only shrinks, compared as a set: a name not on an earlier list is a test the list was grown to hide.
    # The base is the list 964f716b started; HEAD holds the working list, and HEAD~ the last commit.
    for rev in 964f716b HEAD HEAD~; do
        if earlier="$(git -C "$root" show "$rev:tests/not-ported.txt" 2>/dev/null)"; then
            while IFS= read -r name; do
                fail "not ported: $name is on the list but not on the list at $rev"
            done < <(comm -23 <(sort -u "$NOT_PORTED") <(sort -u <<<"$earlier"))
        elif [[ "$rev" == 964f716b ]]; then
            fail "not ported: no list at 964f716b, the base the list only shrinks from"
        fi
    done
    echo "not ported: $(wc -l <"$NOT_PORTED") name(s) listed, $(git -C "$root" show HEAD:tests/not-ported.txt 2>/dev/null | wc -l) at HEAD"
fi

echo
if [[ "$failures" -gt 0 ]]; then
    echo "test.sh: $failures failure(s)" >&2
    exit 1
fi
echo "test.sh: green"
