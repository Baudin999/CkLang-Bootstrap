#!/usr/bin/env bash
# The gate for ckc, the C# bootstrap compiler.
#
#   scripts/test.sh
#
# It builds src/CkLang.slnx, holds src/CkLang.Compiler to its layer order (scripts/check-layers.sh), holds each concept
# to its one owner (scripts/check-owners.sh), checks the parse round trip of every stdlib unit and of every page of a
# compiler test that checks clean, holds every compiler test to its expectations, runs every `test fn` of every program
# of tests/corpus and of book/listings, runs each of them with `ckc run` and holds its exit status to the Int its main
# pins and its stdout to the lines it pins, and builds every program of tests/corpus, tests/examples and book/listings
# and holds its HIR to the invariants. A listing of the book that pins refusals instead is held to exactly them, as a
# compiler test is. Then it holds the book's markdown to its listings, as book/README.md defines, and its appendix of
# diagnostics to the codes ErrorCodes.cs declares. A compiler test is a `.cktest` file anywhere under tests/cktest, in
# the format tests/cktest/README.md defines. Every one of them must pass,
# and every program must build: a test or a program the compiler does not deliver yet waits in tests/cktest_parked,
# tests/corpus_parked or tests/examples_parked, which the gate does not run. Any failure exits 1 and names what failed.
#
# The compiler tests, the programs' tests and runs and the commands the book shows go in one throwaway container of
# scripts/cktest.Dockerfile, so the test programs' memory, linking and execution stay off the host. Without docker or
# the image the gate refuses: no test runs on the host.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/.." && pwd)"

CKC="$root/src/CkLang.CLI/bin/Debug/net10.0/ckc"
STDLIB="$root/tests/stdlib"

# shellcheck source=lib/rotate-cpus.sh
. "$here/lib/rotate-cpus.sh"
# shellcheck source=lib/pins.sh
. "$here/lib/pins.sh"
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
# The programs that run are every program of tests/corpus and every listing of book/listings that pins no refusal, each
# by its path under the root. A listing that pins refusals, one line `// refuses: <code>: <line>, <column>` each in its
# Main.ck, becomes a compiler test of its own pages whose `# refusals` lines are those pins, so `ckc test` holds it to
# exactly those refusals as it holds every compiler test.
programs=()
for dir in "$root"/tests/corpus/*/; do
    programs+=("tests/corpus/$(basename "$dir")")
done
mkdir -p "$scratch/refusals"
# A listing that links to a program of tests/corpus quotes it, and that program runs above already, so it is not run
# again. A listing that links to an app of tests/examples is how that app's tests and runs are gated, so it runs.
corpus="$(realpath "$root/tests/corpus")"
for dir in "$root"/book/listings/*/*/; do
    [[ -d "$dir" ]] || continue
    [[ "$(realpath "$dir")" == "$corpus"/* ]] && continue
    listing="${dir#"$root/book/listings/"}"
    listing="${listing%/}"
    if ! grep -q '^// refuses: ' "$dir/Main.ck" 2>/dev/null; then
        programs+=("book/listings/$listing")
        continue
    fi
    mkdir -p "$scratch/refusals/$(dirname "$listing")"
    {
        for file in "$dir"*; do
            echo "# page: /$(basename "$file")"
            cat "$file"
        done
        echo "# refusals"
        grep '^// refuses: ' "$dir/Main.ck" | sed 's|^// refuses: ||'
    } >"$scratch/refusals/$listing.cktest"
done
printf '%s\n' "${programs[@]}" >"$scratch/programs"

# Each fenced block of the book's chapters, its body written to a file of its own and its place and info string listed;
# a fence still open at the end of its file is listed as `unclosed`. Each `output` block names a command the container
# runs, as book/README.md says.
mkdir -p "$scratch/fences"
(cd "$root" && awk -v out="$scratch/fences" '
    FNR == 1 && inside { print "unclosed\t" place "\t"; inside = 0 }
    !inside && /^```/ {
        inside = 1
        n++
        body = out "/" n
        place = FILENAME ":" FNR
        printf "" >body
        print n "\t" place "\t" substr($0, 4)
        next
    }
    inside && /^```$/ { inside = 0; close(body); next }
    inside { print >body }
    END { if (inside) print "unclosed\t" place "\t" }
' book/src/*.md) >"$scratch/fences.tsv"
while IFS=$'\t' read -r n _ info; do
    read -r kind target verb args <<<"$info"
    [[ "$kind" == output && "$target" == */* && -n "$verb" ]] || continue
    echo "$n ${target%%/*} ${target#*/} $verb $args"
done <"$scratch/fences.tsv" >"$scratch/shown"

# `ckc test` reads every compiler test in memory and holds it to its
# expectations, and runs each `test fn` of every program as a run of its own,
# in one process, against a stdlib it parses once. Then `ckc run` runs each
# program from main, and its exit status and its stdout, in base64, are marked
# by the program's path. Then each command the book shows runs in its listing's
# chapter directory, and its output, in base64, is marked by its block.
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
    -v "$(dirname "$CKC"):/ckc:ro" -v "$root/tests:/tests:ro" -v "$root/book:/book:ro" -v "$scratch:/scratch:ro" "$IMAGE" \
    sh -c 'echo "@@ $(cut -d" " -f1 /proc/uptime) $(grep Cpus_allowed_list /proc/self/status | cut -f2)"
        dotnet /ckc/ckc.dll test /tests/cktest /scratch/refusals $(sed "s|^|/|" /scratch/programs) --stdlib /tests/stdlib 2>&1
        status=$?
        echo "@@ $(cut -d" " -f1 /proc/uptime)"
        while read -r program; do
            dotnet /ckc/ckc.dll run "/$program" --stdlib /tests/stdlib >/tmp/stdout 2>/dev/null
            echo "@run $program $?"
            echo "@out $program $(base64 -w0 /tmp/stdout)"
        done </scratch/programs
        while read -r block chapter listing verb args; do
            cd "/book/listings/$chapter" || continue
            if [ "$verb" = run ]; then
                dotnet /ckc/ckc.dll run "$listing" $args --stdlib /tests/stdlib >/tmp/shown 2>/dev/null
            else
                dotnet /ckc/ckc.dll "$verb" "$listing" $args --stdlib /tests/stdlib >/tmp/shown 2>&1
            fi
            echo "@show $block $(base64 -w0 /tmp/shown)"
        done </scratch/shown
        echo "@@ $(cut -d" " -f1 /proc/uptime)"
        exit $status')" || status=$?
ended="$(uptime_now)"
# Every failure prints, each with its detail.
grep -vE '^(@@ |@run |@out |@show |ok    )' <<<"$out" || true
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
# as the run's exit status. Each program pins that Int in its Main.ck,
# one line `// returns: <Int>` after the comment that derives it from the
# language's rules, never from a run; the run above must exit with its low 8
# bits. It pins each line it writes on stdout the same way, in order, one line
# `// prints: <line>` each, and the run's stdout must be exactly those lines,
# each ended by a line break: a program that pins none writes nothing.
ran=0
for name in "${programs[@]}"; do
    dir="$root/$name"
    if ! pin="$(pinned_return "$dir/Main.ck" 2>"$scratch/why")"; then
        fail "runs: $name/Main.ck $(<"$scratch/why")"
        continue
    fi

    want="$(exit_status "$pin")"
    got="$(grep "^@run $name " <<<"$out" | cut -d' ' -f3)"
    if [[ "$got" != "$want" ]]; then
        fail "runs: $name exits ${got:-nothing}, not $want, the low 8 bits of the $pin main returns"
        continue
    fi

    printed="$(pinned_lines "$dir/Main.ck" | base64 -w0)"
    wrote="$(grep "^@out $name " <<<"$out" | cut -d' ' -f3)"
    if [[ "$wrote" != "$printed" ]]; then
        fail "runs: $name writes $(base64 -d <<<"$wrote" | od -An -c | tr -s ' ' | head -c 200) on stdout, not the lines its \`// prints:\` lines pin"
        continue
    fi

    ran=$((ran + 1))
done
echo "runs: $ran exited with the low 8 bits of main's Int and wrote the lines they pin"

echo "== programs"
# Every program that runs and every program of tests/examples builds through
# the whole pipeline to a binary, and its HIR holds the invariants every
# compiler test holds (`ckc invariants`). A refusal fails, as a crash does: a
# program the compiler does not build yet waits in tests/corpus_parked or
# tests/examples_parked.
built=0
for dir in "${programs[@]/#/$root/}" "$root"/tests/examples/*/; do
    [[ -d "$dir" ]] || continue
    name="${dir#"$root/"}"
    name="${name%/}"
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

echo "== book"
# The chapters say only what a listing the gate runs shows, as book/README.md
# defines. A `ck` block names its listing's file, and its body is that file, or
# the region between `// ANCHOR: <name>` and `// ANCHOR_END: <name>`, with
# every anchor line left out. An `output` block names a listing and a ckc verb,
# and its body is what that command printed in the container above. An `sh` or
# `text` block is not checked, and any other block, an untagged one included,
# fails. SUMMARY.md links every chapter file, and every link names a file.
listings="$root/book/listings"
shown=0
while IFS=$'\t' read -r n place info; do
    read -r kind target verb _ <<<"$info"
    if [[ "$n" == unclosed ]]; then
        fail "book: $place opens a block it never closes"
        continue
    fi

    case "$kind" in
    ck)
        file="${target%%#*}"
        region=""
        [[ "$target" == *"#"* ]] && region="${target#*#}"
        if [[ -z "$file" || ! -f "$listings/$file" ]]; then
            fail "book: $place shows CkLang that names no listing file, \`${target:-nothing}\`"
            continue
        fi
        status=0
        awk -v name="$region" '
            name != "" && $0 ~ "^[ \t]*// ANCHOR_END: " name "$" { inside = 0; next }
            name != "" && $0 ~ "^[ \t]*// ANCHOR: " name "$" { inside = 1; found = 1; next }
            /^[ \t]*\/\/ ANCHOR(_END)?: / { next }
            name == "" || inside { print }
            END { exit name != "" && !found }
        ' "$listings/$file" >"$scratch/want" || status=$?
        if [[ "$status" -ne 0 ]]; then
            fail "book: $place shows the region \`$region\`, which $file does not mark"
            continue
        fi
        cmp -s "$scratch/want" "$scratch/fences/$n" ||
            fail "book: $place does not show $target as it stands: $(diff "$scratch/fences/$n" "$scratch/want" | head -3 | paste -sd' ')"
        ;;
    output)
        if [[ "$target" != */* || -z "$verb" || ! -e "$listings/$target" ]]; then
            fail "book: $place shows output of \`${target:-nothing}\`, which is no listing with a verb"
            continue
        fi
        printed="$(grep "^@show $n " <<<"$out" | cut -d' ' -f3)"
        if [[ "$printed" != "$(base64 -w0 "$scratch/fences/$n")" ]]; then
            fail "book: $place does not show what \`ckc $verb\` prints for $target: $(base64 -d <<<"$printed" | head -3 | paste -sd' ')"
            continue
        fi
        shown=$((shown + 1))
        ;;
    sh | text) ;;
    *) fail "book: $place opens a block of \`${kind:-no kind}\`, not ck, output, sh or text" ;;
    esac
done <"$scratch/fences.tsv"
# The appendix of diagnostics lists every code ErrorCodes.cs declares and no other, once each, in its two tables: the
# codes a program's source triggers under `## Every code`, each with a compiler test of tests/cktest that pins it in its
# `# refusals` or `# warnings`, and ckc's own codes under `## The tool's own codes`.
appendix="$root/book/src/18-diagnostics.md"
declared="$(grep -oE '= "E[0-9]{4}";' "$root/src/CkLang.Compiler/foundation/ErrorCodes.cs" | grep -oE 'E[0-9]{4}' | sort)"
listed="$(grep -oE '^\| E[0-9]{4} \|' "$appendix" | grep -oE 'E[0-9]{4}' | sort)"
missing="$(comm -23 <(echo "$declared") <(echo "$listed") | paste -sd' ')"
extra="$(comm -13 <(echo "$declared") <(echo "$listed") | paste -sd' ')"
twice="$(uniq -d <<<"$listed" | paste -sd' ')"
[[ -z "$missing" ]] || fail "book: 18-diagnostics.md lists no row for $missing, which ErrorCodes.cs declares"
[[ -z "$extra" ]] || fail "book: 18-diagnostics.md lists $extra, which ErrorCodes.cs does not declare"
[[ -z "$twice" ]] || fail "book: 18-diagnostics.md lists $twice more than once"
while IFS= read -r row; do
    code="$(grep -oE 'E[0-9]{4}' <<<"$row" | head -1)"
    test="$(grep -oE '`[a-z0-9_]+` \|$' <<<"$row" | tr -d '` |')"
    file="$(find "$root/tests/cktest" -name "$test.cktest" 2>/dev/null | head -1)"
    if [[ -z "$test" || -z "$file" ]]; then
        fail "book: 18-diagnostics.md names for $code no compiler test of tests/cktest"
        continue
    fi
    awk -v code="$code" '
        /^# / { pinning = ($0 == "# refusals" || $0 == "# warnings"); next }
        pinning && index($0, code ": ") == 1 { found = 1 }
        END { exit !found }
    ' "$file" || fail "book: 18-diagnostics.md says $test triggers $code, which it does not pin"
done < <(awk '/^## Every code$/ { inside = 1; next } /^## / { inside = 0 } inside && /^\| E[0-9]{4} \|/' "$appendix")
summary="$root/book/src/SUMMARY.md"
mapfile -t linked < <(grep -oE '\]\([^)]+\)' "$summary" | sed -E 's/^\]\(|\)$//g')
for chapter in "${linked[@]}"; do
    [[ -f "$root/book/src/$chapter" ]] || fail "book: SUMMARY.md links $chapter, which is no file"
done
for file in "$root"/book/src/*.md; do
    chapter="$(basename "$file")"
    [[ "$chapter" == SUMMARY.md ]] && continue
    printf '%s\n' "${linked[@]}" | grep -qxF "$chapter" || fail "book: SUMMARY.md does not link $chapter"
done
echo "book: $(wc -l <"$scratch/fences.tsv") blocks read, $shown outputs shown as their commands print them"

echo
if [[ "$failures" -gt 0 ]]; then
    echo "test.sh: $failures failure(s)" >&2
    exit 1
fi
echo "test.sh: green"
