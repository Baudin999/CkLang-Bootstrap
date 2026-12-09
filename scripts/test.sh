#!/usr/bin/env bash
# The gate for ckc, the C# bootstrap compiler.
#
#   scripts/test.sh [--verbose]
#
# It builds src/CkLang.slnx, holds src/CkLang.Compiler to its layer order (scripts/check-layers.sh), holds each concept
# to its one owner (scripts/check-owners.sh), checks the parse round trip of every stdlib unit and of every page of a
# compiler test that checks clean, holds every compiler test to its expectations, and compiles every program of
# tests/corpus, tests/examples and book/listings once: that one compile runs every `test fn` of the program, holds its
# HIR to the invariants and links its main. The gate then runs each main it linked of tests/corpus and book/listings and
# holds its exit status to the Int its main pins and its stdout to the lines it pins. A listing of the book that pins
# refusals instead is held to exactly them, as a compiler test is. Then it holds the book's markdown to its listings, as
# book/README.md defines, and its appendix of diagnostics to the codes ErrorCodes.cs declares. A compiler test is a
# `.cktest` file anywhere under tests/cktest, in the format tests/cktest/README.md defines. Every one of them must pass,
# and every program must build: a test or a program the compiler does not deliver yet waits in tests/cktest_parked,
# tests/corpus_parked or tests/examples_parked, which the gate does not run. Any failure exits 1 and names what failed.
#
# The compiler tests, the programs' tests and runs and the commands the book shows go in one throwaway container of
# scripts/cktest.Dockerfile, so the test programs' memory, linking and execution stay off the host. Without docker or
# the image the gate refuses: no test runs on the host.
#
# Everything after the build is timed, and the gate prints that time before its verdict, so a slowdown shows. With
# --verbose it also prints, under `== time`, the load average it started at, the wall time of each of its steps, and
# what `ckc test --times` and `ckc batch --times` print of where their time went: each compile phase summed over
# every test, and the slowest tests and commands. The flag changes no check, no verdict and no failure line.
set -euo pipefail

times=""
case "${1-}" in
"") ;;
--verbose) times="--times" ;;
*)
    echo "usage: scripts/test.sh [--verbose]" >&2
    exit 2
    ;;
esac
read -r load _ </proc/loadavg

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/.." && pwd)"

# The gate builds ckc as it ships, optimised: scripts/deploy-local.sh publishes the Release build.
CKC="$root/src/CkLang.CLI/bin/Release/net10.0/ckc"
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

# The milliseconds from the moment <since>, an $EPOCHREALTIME, to now, into <var>.
since() {
    local now="$EPOCHREALTIME"
    printf -v "$2" '%d' $(((${now/./} - ${1/./}) / 1000))
}

echo "== build"
building="$EPOCHREALTIME"
CK_CPU_LIST="$cpu_list" "$here/dotnet-guard.sh" build "$root/src/CkLang.slnx" -c Release -warnaserror -v:q -nologo ||
    { echo "test.sh: the build is red" >&2; exit 1; }
[[ -x "$CKC" ]] || { echo "test.sh: no ckc at $CKC after the build" >&2; exit 1; }
built="$EPOCHREALTIME"
since "$building" build_took

# The layers and the owners only read the sources, so they run beside the container, and print once it is done. Each
# writes its own wall time to <name>.ms.
mkdir -p "$scratch/checks"
check() {
    local started="$EPOCHREALTIME" status=0 took
    run "$here/check-$1.sh" >"$scratch/checks/$1.out" 2>"$scratch/checks/$1.err" || status=$?
    since "$started" took
    echo "$took" >"$scratch/checks/$1.ms"
    return "$status"
}
check layers &
layers=$!
check owners &
owners=$!

# The programs that run are every program of tests/corpus and every listing of book/listings that pins no refusal, each
# by its path under the root. A listing that pins refusals, one line `// refuses: <code>: <line>, <column>` each in its
# Main.ck, becomes a compiler test of its own pages, folders included, whose `# refusals` lines are those pins, so
# `ckc test` holds it to exactly those refusals as it holds every compiler test. A listing that links to a program of
# tests/corpus quotes it, and that program runs already, so it is not run again. A listing that links to an app of
# tests/examples is how that app's tests and runs are gated, so it runs.
programs=()
for dir in "$root"/tests/corpus/*/; do
    dir="${dir%/}"
    programs+=("tests/corpus/${dir##*/}")
done
folders=()
for dir in "$root"/book/listings/*/*/; do
    [[ -d "$dir" ]] && folders+=("${dir%/}")
done
examples=()
for dir in "$root"/tests/examples/*/; do
    [[ -d "$dir" ]] && examples+=("${dir%/}")
done
corpus="$(realpath "$root/tests/corpus")"
mapfile -t real < <(realpath "${folders[@]}" "${examples[@]}")
mapfile -t refusing < <(cd "$root/book/listings" && grep -l '^// refuses: ' -- */*/Main.ck 2>/dev/null || true)
declare -A refuses=()
for main in "${refusing[@]}"; do
    refuses["${main%/Main.ck}"]=1
done
declare -A linked=()
mkdir -p "$scratch/refusals"
pages=()
for i in "${!folders[@]}"; do
    [[ "${real[$i]}" == "$corpus"/* ]] && continue
    listing="${folders[$i]#"$root/book/listings/"}"
    if [[ -z "${refuses[$listing]-}" ]]; then
        programs+=("book/listings/$listing")
        linked["${real[$i]}"]=1
        continue
    fi
    mkdir -p "$scratch/refusals/${listing%/*}"
    mapfile -t files < <(find -L "${folders[$i]}" -type f | sort)
    pages+=("@$scratch/refusals/$listing.cktest" "%${folders[$i]}/" "${files[@]}")
done
# Each refusing listing's compiler test: every file of the listing, folders and links followed, as a page named by its
# path in the listing, then its pins as the `# refusals` lines.
LC_ALL=C awk '
    function flush() {
        if (test == "") return
        print "# refusals" >test
        printf "%s", refusals >test
        close(test)
    }
    BEGIN {
        for (n = 1; n < ARGC; n++) {
            if (substr(ARGV[n], 1, 1) == "@") {
                flush()
                test = substr(ARGV[n], 2)
                refusals = ""
                printf "" >test
                continue
            }
            if (substr(ARGV[n], 1, 1) == "%") {
                dir = substr(ARGV[n], 2)
                continue
            }
            name = substr(ARGV[n], length(dir) + 1)
            print "# page: /" name >test
            while ((getline line <ARGV[n]) > 0) {
                print line >test
                if (name == "Main.ck" && line ~ /^\/\/ refuses: /) refusals = refusals substr(line, length("// refuses: ") + 1) "\n"
            }
            close(ARGV[n])
        }
        flush()
    }
' "${pages[@]}"
# Every program builds, and an app of tests/examples no listing runs builds too.
compiled=("${programs[@]}")
for i in "${!examples[@]}"; do
    [[ -n "${linked[${real[$((${#folders[@]} + i))]}]-}" ]] || compiled+=("${examples[$i]#"$root/"}")
done
printf '/%s\n' "${compiled[@]}" >"$scratch/compiled"
for i in "${!programs[@]}"; do
    echo "$((i + 1)) /${programs[$i]}"
done >"$scratch/runs"
mkdir -p "$scratch/pins"
mains=("${programs[@]/#/$root/}")
mapfile -t pinned < <(pins "$scratch/pins" "${mains[@]/%//Main.ck}")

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

# The commands the batch runs in the container, one per line, by the directory each runs in: the round trip of every
# stdlib unit, then the command of every `output` block but `run`, whose body is the stdout of the program's own run.
units=()
for file in "$STDLIB"/*; do
    units+=("${file##*/}")
done
declare -A command=()
{
    for unit in "${units[@]}"; do
        echo "/ roundtrip /tests/stdlib/$unit"
    done
    commands="${#units[@]}"
    while IFS=$'\t' read -r n _ info; do
        read -r kind target verb args <<<"$info"
        [[ "$kind" == output && "$target" == */* && -n "$verb" && "$verb" != run ]] || continue
        commands=$((commands + 1))
        command[$n]="$commands"
        echo "/book/listings/${target%%/*} $verb ${target#*/} $args"
    done <"$scratch/fences.tsv"
} >"$scratch/commands"

echo "== tests"
# One container runs it all on the gate's CPUs: no network, a read-only root and read-only mounts but the one it writes
# its results to, its scratch in a tmpfs that may execute the binaries it links. dockerd starts the container, so
# taskset does not reach it; --cpuset-cpus keeps it on the gate's CPUs. `ckc batch` runs the commands above beside
# `ckc test`, which holds every compiler test to its expectations and compiles each program once, on one worker per
# CPU: it runs the program's tests, holds its HIR to the invariants and links its main under /tmp/bin. Then each main
# linked of a program that runs runs, on every CPU at once, and its exit status and stdout are written by the program's
# number. The container marks its start, the tests' end, the runs' end and the batch's end on /proc/uptime, the clock
# it shares with the host, so each is timed apart. Its two ckc processes compile on every CPU for seconds, and each
# jits its methods optimised at once: with tiered compilation a hot method waits at its unoptimised tier while the
# thousands of methods the batch jits keep its promotion back, and the summed work took half again as long.
cat >"$scratch/inside.sh" <<'INSIDE'
mark() { cut -d' ' -f1 /proc/uptime >>/out/marks; }
mark
grep Cpus_allowed_list /proc/self/status | cut -f2 >/out/cpus
dotnet /ckc/ckc.dll batch /scratch/commands -o /out/shown --stdlib /tests/stdlib "$@" >/out/batch 2>&1 &
batch=$!
dotnet /ckc/ckc.dll test /tests/cktest /scratch/refusals $(cat /scratch/compiled) -o /tmp/bin --stdlib /tests/stdlib "$@" >/out/tests 2>&1
echo $? >/out/tests.status
mark
mkdir /out/runs
xargs -P "$(nproc)" -n 2 sh -c '"/tmp/bin$1" </dev/null >"/out/runs/$0" 2>/dev/null; echo $? >"/out/runs/$0.status"' </scratch/runs
mark
wait $batch
echo $? >/out/batch.status
mark
INSIDE
mkdir -p "$scratch/out"
since "$built" prepare_took
started="$(cut -d' ' -f1 /proc/uptime)"
status=0
docker run --rm --network none --read-only --cpuset-cpus "$cpu_list" \
    --memory 2g --pids-limit 256 --user "$(id -u):$(id -g)" \
    --tmpfs /tmp:rw,exec,size=256m --tmpfs /dev/shm:rw,exec,size=256m \
    -e DOTNET_EnableDiagnostics=0 -e DOTNET_TieredCompilation=0 \
    -v "$(dirname "$CKC"):/ckc:ro" -v "$root/tests:/tests:ro" -v "$root/book:/book:ro" -v "$scratch:/scratch:ro" \
    -v "$scratch/out:/out" "$IMAGE" sh /scratch/inside.sh $times || status=$?
ended="$(cut -d' ' -f1 /proc/uptime)"
reading="$EPOCHREALTIME"
out="$scratch/out"
ms() { awk -v a="$1" -v b="$2" 'BEGIN { printf "%d", (b - a) * 1000 }'; }
cpus() { tr , '\n' <<<"$1" | awk -F- '{ for (c = $1; c <= ($2 == "" ? $1 : $2); c++) print c }' | sort -n | paste -sd,; }
# Every failure prints, each with its detail. The warnings `ckc test` prints are read under `== corpus`.
# The lines that start with `time  ` say where the time went, which `== time` prints under --verbose.
grep -v -e '^ok    ' -e '^time  ' "$out/tests" 2>/dev/null | grep -v '^tests: [0-9]* passed, [0-9]* failed$' |
    grep -v ': warning\[' || true
mapfile -t marks <"$out/marks" 2>/dev/null || marks=()
if [[ "${#marks[@]}" -ne 4 || ! -s "$out/tests.status" ]]; then
    fail "tests: the container did not run ckc test to its end, status $status"
else
    read -r tested <"$out/tests.status"
    read -r allowed <"$out/cpus"
    container_took="$(ms "$started" "${marks[0]}")"
    tests_took="$(ms "${marks[0]}" "${marks[1]}")"
    runs_took="$(ms "${marks[1]}" "${marks[2]}")"
    batch_took="$(ms "${marks[0]}" "${marks[3]}")"
    teardown_took="$(ms "${marks[3]}" "$ended")"
    echo "tests: CPUs $allowed, container start $container_took ms, tests $tests_took ms, runs $runs_took ms," \
        "batch $batch_took ms, teardown $teardown_took ms"
    [[ "$(cpus "$allowed")" == "$(cpus "$cpu_list")" ]] ||
        fail "tests: the container may run on CPUs $allowed, not $cpu_list"
    # The summary reads N passed, 0 failed: every test passed.
    summary="$(tail -n 1 "$out/tests")"
    if [[ "$summary" =~ ^tests:\ ([0-9]+)\ passed,\ ([0-9]+)\ failed$ ]]; then
        echo "$summary"
        passed="${BASH_REMATCH[1]}"
        failed="${BASH_REMATCH[2]}"
        [[ "$failed" == 0 && "$tested" -eq 0 ]] ||
            fail "tests: $passed passed, $failed failed, status $tested"
    else
        fail "tests: ckc test stopped before its summary, status $tested"
    fi
fi

# What each command of the batch printed, against what the book's blocks and the program runs show, compared at once.
declare -A sum=()
while read -r hash file; do
    sum[$file]="$hash"
done < <(cd "$scratch" && find pins fences out/runs out/shown -type f ! -name '*.status' -print0 2>/dev/null | xargs -0 -r sha256sum)
# Whether the files <a> and <b>, under the scratch directory, hold the same bytes; a file that is missing holds none.
same() {
    [[ -n "${sum[$1]-}" && "${sum[$1]-}" == "${sum[$2]-}" ]]
}

echo "== round trip"
# The batch ran every command to its end, or nothing it printed is read: its own failure is the one named.
batch=""
[[ -s "$out/batch.status" ]] && read -r batch <"$out/batch.status"
batched=()
if [[ "$batch" != 0 ]]; then
    cat "$out/batch" >&2 2>/dev/null || true
    fail "batch: ckc batch exits ${batch:-nothing}, so no command of it is read"
else
    # The statuses come first, one per command, and the lines that start with `time  ` after them.
    mapfile -t batched <"$out/batch"
fi
# Every stdlib unit prints back to its exact bytes through the one parser.
for i in "${!units[@]}"; do
    [[ "$batch" == 0 ]] || break
    if [[ "${batched[$i]-}" != 0 ]]; then
        cat "$out/shown/$((i + 1))" >&2 2>/dev/null || true
        fail "stdlib: ${units[$i]} does not round-trip"
    fi
done

echo "== runs"
# `ckc test` linked each program's main, and the container ran that very binary: exit_group keeps the low 8 bits of the
# Int main returns as the run's exit status. Each program pins that Int in its Main.ck, one line `// returns: <Int>`
# after the comment that derives it from the language's rules, never from a run; the run must exit with its low 8 bits.
# It pins each line it writes on stdout the same way, in order, one line `// prints: <line>` each, and the run's stdout
# must be exactly those lines, each ended by a line break: a program that pins none writes nothing.
ran=0
for i in "${!programs[@]}"; do
    name="${programs[$i]}"
    n=$((i + 1))
    read -r count pin <<<"${pinned[$i]}"
    pin_problem "$count" problem
    if [[ -n "$problem" ]]; then
        fail "runs: $name/Main.ck $problem"
        continue
    fi

    exit_status "$pin" want
    got=""
    [[ -s "$out/runs/$n.status" ]] && read -r got <"$out/runs/$n.status"
    if [[ "$got" != "$want" ]]; then
        fail "runs: $name exits ${got:-nothing}, not $want, the low 8 bits of the $pin main returns"
        continue
    fi

    if ! same "pins/$n" "out/runs/$n"; then
        fail "runs: $name writes $(od -An -c "$out/runs/$n" 2>/dev/null | tr -s ' ' | head -c 200) on stdout, not the lines its \`// prints:\` lines pin"
        continue
    fi

    ran=$((ran + 1))
done
echo "runs: $ran exited with the low 8 bits of main's Int and wrote the lines they pin"

echo "== corpus"
# A corpus program compiles clean, as tests/corpus/README.md says: each warning `ckc test` printed of one fails, unless
# scripts/corpus-warnings.allow lists it with the gap in the compiler that leaves it. A listed warning the compile no
# longer gives fails too, so the list only shrinks.
declare -A allowed=()
while IFS= read -r line; do
    [[ -z "$line" || "$line" == "#"* ]] && continue
    allowed["${line%%]*}]"]=listed
done <"$here/corpus-warnings.allow"
while IFS= read -r warning; do
    place="${warning#/}"
    key="${place%%]*}]"
    if [[ -n "${allowed[$key]-}" ]]; then
        allowed[$key]=given
        continue
    fi
    fail "corpus: $place"
done < <(grep '^/tests/corpus/[^ ]*: warning\[' "$out/tests" 2>/dev/null)
for key in "${!allowed[@]}"; do
    [[ "${allowed[$key]}" == given ]] || fail "corpus: scripts/corpus-warnings.allow lists $key, which no compile gives"
done
echo "corpus: ${#allowed[@]} warnings allowed by scripts/corpus-warnings.allow, every other one fails"

echo "== book"
since "$reading" reading_took
book="$EPOCHREALTIME"
# The chapters say only what a listing the gate runs shows, as book/README.md
# defines. A `ck` block names its listing's file, and its body is that file, or
# the region between `// ANCHOR: <name>` and `// ANCHOR_END: <name>`, with
# every anchor line left out. An `output` block names a listing and a ckc verb,
# and its body is what that command printed in the container above; for `run`,
# the stdout of the program's run. An `sh` or `text` block is not checked, and
# any other block, an untagged one included, fails. SUMMARY.md links every
# chapter file, and every link names a file.
listings="$root/book/listings"
# Each `ck` block that names a listing file, its file and its region, then the body each shows, cut from its file in
# one pass; a block whose region its file does not mark is printed.
declare -A unmarked=()
while read -r n; do
    unmarked[$n]=1
done < <(
    while IFS=$'\t' read -r n _ info; do
        read -r kind target _ <<<"$info"
        file="${target%%#*}"
        [[ "$kind" == ck && -n "$file" && -f "$listings/$file" ]] || continue
        region=""
        [[ "$target" == *"#"* ]] && region="${target#*#}"
        printf '%s\t%s\t%s\n' "$n" "$listings/$file" "$region"
    done <"$scratch/fences.tsv" | awk -F'\t' -v out="$scratch/fences" '
        {
            want = out "/" $1 ".want"
            name = $3
            inside = 0
            found = 0
            printf "" >want
            while ((getline line <$2) > 0) {
                if (name != "" && line ~ "^[ \t]*// ANCHOR_END: " name "$") { inside = 0; continue }
                if (name != "" && line ~ "^[ \t]*// ANCHOR: " name "$") { inside = 1; found = 1; continue }
                if (line ~ /^[ \t]*\/\/ ANCHOR(_END)?: /) continue
                if (name == "" || inside) print line >want
            }
            close($2)
            close(want)
            if (name != "" && !found) print $1
        }
    '
)
while read -r hash file; do
    sum[$file]="$hash"
done < <(cd "$scratch" && find fences -name '*.want' -print0 | xargs -0 -r sha256sum)
# The program each `run` block shows: the one the gate ran from the same directory.
declare -A program=()
mapfile -t real < <(realpath "${programs[@]/#/$root/}")
for i in "${!programs[@]}"; do
    program["${real[$i]}"]=$((i + 1))
done
shown=0
while IFS=$'\t' read -r n place info; do
    read -r kind target verb args <<<"$info"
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
        if [[ -n "${unmarked[$n]-}" ]]; then
            fail "book: $place shows the region \`$region\`, which $file does not mark"
            continue
        fi
        same "fences/$n.want" "fences/$n" ||
            fail "book: $place does not show $target as it stands: $(diff "$scratch/fences/$n" "$scratch/fences/$n.want" | head -3 | paste -sd' ')"
        ;;
    output)
        if [[ "$target" != */* || -z "$verb" || ! -e "$listings/$target" ]]; then
            fail "book: $place shows output of \`${target:-nothing}\`, which is no listing with a verb"
            continue
        fi
        if [[ "$verb" == run ]]; then
            ran=""
            [[ -n "$args" ]] || ran="${program[$(realpath "$listings/$target")]-}"
            if [[ -z "$ran" ]]; then
                fail "book: $place shows \`ckc run\` for $target${args:+ $args}, which is no program the gate runs as it stands"
                continue
            fi
            printed="out/runs/$ran"
        else
            [[ "$batch" == 0 ]] || continue
            printed="out/shown/${command[$n]}"
        fi
        if ! same "fences/$n" "$printed"; then
            fail "book: $place does not show what \`ckc $verb\` prints for $target: $(head -3 "$scratch/$printed" 2>/dev/null | paste -sd' ')"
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
# The first compiler test of each name, in the order find walks tests/cktest.
declare -A tests=()
while IFS= read -r file; do
    test="${file##*/}"
    test="${test%.cktest}"
    [[ -n "${tests[$test]-}" ]] || tests[$test]="$file"
done < <(find "$root/tests/cktest" -name '*.cktest' 2>/dev/null)
rows=()
while IFS= read -r row; do
    [[ "$row" =~ (E[0-9]{4}) ]]
    code="${BASH_REMATCH[1]}"
    test=""
    [[ "$row" =~ \`([a-z0-9_]+)\`\ \|$ ]] && test="${BASH_REMATCH[1]}"
    if [[ -z "$test" || -z "${tests[$test]-}" ]]; then
        fail "book: 18-diagnostics.md names for $code no compiler test of tests/cktest"
        continue
    fi
    rows+=("$code" "$test" "${tests[$test]}")
done < <(awk '/^## Every code$/ { inside = 1; next } /^## / { inside = 0 } inside && /^\| E[0-9]{4} \|/' "$appendix")
# Each row's test pins its code in its `# refusals` or `# warnings` lines; one pass prints every row whose test does not.
while read -r code test; do
    fail "book: 18-diagnostics.md says $test triggers $code, which it does not pin"
done < <(awk '
    BEGIN {
        for (n = 1; n + 2 < ARGC; n += 3) {
            code = ARGV[n]
            found = 0
            pinning = 0
            while ((getline line <ARGV[n + 2]) > 0) {
                if (line ~ /^# /) { pinning = (line == "# refusals" || line == "# warnings"); continue }
                if (pinning && index(line, code ": ") == 1) found = 1
            }
            close(ARGV[n + 2])
            if (!found) print code, ARGV[n + 1]
        }
    }
' "${rows[@]}")
summary="$root/book/src/SUMMARY.md"
mapfile -t links < <(grep -oE '\]\([^)]+\)' "$summary" | sed -E 's/^\]\(|\)$//g')
declare -A chapters=()
for chapter in "${links[@]}"; do
    chapters[$chapter]=1
    [[ -f "$root/book/src/$chapter" ]] || fail "book: SUMMARY.md links $chapter, which is no file"
done
for file in "$root"/book/src/*.md; do
    chapter="${file##*/}"
    [[ "$chapter" == SUMMARY.md ]] && continue
    [[ -n "${chapters[$chapter]-}" ]] || fail "book: SUMMARY.md does not link $chapter"
done
blocks=0
while read -r _; do
    blocks=$((blocks + 1))
done <"$scratch/fences.tsv"
echo "book: $blocks blocks read, $shown outputs shown as their commands print them"

since "$book" book_took
echo "== layers"
wait "$layers" || fail "layers: a layer names a later layer"
cat "$scratch/checks/layers.out"
cat "$scratch/checks/layers.err" >&2

echo "== owners"
wait "$owners" || fail "owners: a concept is implemented outside its one owner"
cat "$scratch/checks/owners.out"
cat "$scratch/checks/owners.err" >&2

if [[ -n "$times" ]]; then
    echo "== time"
    echo "load average at the start: $load"
    printf '%8s ms  %s\n' "$build_took" "build" \
        "$prepare_took" "listing the programs, the pins and the book's blocks" \
        "${container_took-?}" "container start" \
        "${tests_took-?}" "ckc test, to its end" \
        "${runs_took-?}" "the runs, after ckc test" \
        "${batch_took-?}" "ckc batch, from the container's start to its end, which waits on the runs" \
        "${teardown_took-?}" "container teardown" \
        "$reading_took" "reading the tests, the round trip, the runs and the corpus" \
        "$book_took" "the book check" \
        "$(cat "$scratch/checks/layers.ms" 2>/dev/null || echo ?)" "layers, beside the container" \
        "$(cat "$scratch/checks/owners.ms" 2>/dev/null || echo ?)" "owners, beside the container"
    grep -h '^time  ' "$out/tests" "$out/batch" 2>/dev/null | cut -c7- || true
fi

echo
since "$built" took
echo "test.sh: $took ms from the end of the build to the verdict"
if [[ "$failures" -gt 0 ]]; then
    echo "test.sh: $failures failure(s)" >&2
    exit 1
fi
echo "test.sh: green"
