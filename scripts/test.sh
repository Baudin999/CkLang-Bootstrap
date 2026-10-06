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
scratch="$(mktemp -d)"
trap 'rm -rf "$scratch"' EXIT

failures=0
fail() {
    echo "FAIL  $*" >&2
    failures=$((failures + 1))
}

# Writes the pages of the compiler test $1 into the project directory $2, its
# trap lines to $3 and its expected lines to $4. A section runs to the next
# header, and a page loses its trailing blank lines.
unpack() {
    awk -v dir="$2" -v traps="$3" -v expected="$4" '
        function flush() {
            if (page == "") return
            sub(/\n+$/, "\n", body)
            printf "%s", body > page
            close(page)
            page = ""
        }
        /^# page: \// {
            flush()
            page = dir substr($0, 9)
            path = page
            sub(/\/[^\/]*$/, "", path)
            system("mkdir -p \"" path "\"")
            body = ""
            section = "page"
            next
        }
        /^# trap$/ { flush(); section = "trap"; next }
        /^# expected:$/ { flush(); section = "expected"; next }
        section == "page" { body = body $0 "\n"; next }
        section == "trap" { print > traps; next }
        section == "expected" { print > expected; next }
    ' "$1"
    touch "$3" "$4"
}

# Answers a `runs:` or `typecheck:` expected line from `ckc run`: prints what
# was checked and returns 1 when the run disagrees. $1 = the project directory,
# $2 = the expected line, $3 = the stdlib directory.
run_outcome() {
    local output report
    output="$(run "$CKC" run "$1" --stdlib "$3" 2>&1 >/dev/null)" || true
    report="$(tail -n 1 <<<"$output")"
    case "$2" in
        "runs: "*)
            local want="exit ${2#runs: }"
            echo "$want"
            [[ "$report" == *", $want" || "$report" == *", $want, "* ]] || { echo "$output"; return 1; }
            ;;
        "typecheck: "*)
            local code="${2#typecheck: }"
            echo "build failed with $code"
            [[ "$report" == "ckc run: build failed"* && "$output" == *"$code"* ]] || { echo "$output"; return 1; }
            ;;
    esac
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
count=0
while IFS= read -r file; do
    name="${file#"$CKTESTS"/}"
    name="${name%.cktest}"
    dir="$scratch/pages/$name"
    meta="$scratch/meta/$name"
    mkdir -p "$dir" "$meta"
    unpack "$file" "$dir" "$meta/trap" "$meta/expected"
    count=$((count + 1))

    # A page under /stdlib/ replaces that unit of tests/stdlib for this test.
    stdlib="$STDLIB"
    if [[ -d "$dir/stdlib" ]]; then
        stdlib="$meta/stdlib"
        cp -r "$STDLIB" "$stdlib"
        cp "$dir/stdlib"/* "$stdlib"/
    fi

    # Only a program that checks clean has a whole tree to print back. A test
    # pinned to a parse refusal, such as `assoc` and its E0146, has none.
    if grep -qx 'check clean' "$meta/expected"; then
        while IFS= read -r page; do
            run "$CKC" roundtrip "$page" --stdlib "$stdlib" ||
                fail "$name: ${page#"$dir"/} does not round-trip"
        done < <(find "$dir" -name '*.ck' | sort)
    fi

    while IFS= read -r line; do
        case "$line" in '') continue ;; esac
        code="${line%%:*}"
        at="${line#*: }"
        want=":${at%%, *}:${at#*, }: error[$code]"
        out="$(run "$CKC" check "$dir" --stdlib "$stdlib" 2>&1)" || true
        if [[ "$out" == *"$want"* ]]; then
            echo "ok    $name: trap $line"
        else
            fail "$name: \`check\` does not trap \`$line\`:"
            echo "$out" | head -6 | sed 's/^/      /' >&2
        fi
    done <"$meta/trap"

    while IFS= read -r line; do
        case "$line" in '' | '//'*) continue ;; esac
        case "$line" in
            "runs: "* | "typecheck: "*)
                if out="$(run_outcome "$dir" "$line" "$stdlib")"; then
                    echo "ok    $name: run $(head -n 1 <<<"$out")"
                else
                    fail "$name: \`run\` does not answer \`$line\`:"
                    echo "$out" | head -7 | sed 's/^/      /' >&2
                fi
                continue
                ;;
            "check "* | "memory "* | "flow "*) ;;
            *)
                fail "$name: \`$line\` is not an expectation the gate knows"
                continue
                ;;
        esac
        verb="${line%% *}"
        want="${line#* }"
        out="$(run "$CKC" "$verb" "$dir" --stdlib "$stdlib" 2>&1)" || true
        if [[ "$want" == clean ]]; then
            want="is clean"
        fi
        if [[ "$out" == *"$want"* ]]; then
            echo "ok    $name: $verb $want"
        else
            fail "$name: \`$verb\` output does not contain \`$want\`:"
            echo "$out" | head -6 | sed 's/^/      /' >&2
        fi
    done <"$meta/expected"
done < <(find "$CKTESTS" -name '*.cktest' | sort)
[[ "$count" -gt 0 ]] || fail "compiler tests: no .cktest file under $CKTESTS"

echo
if [[ "$failures" -gt 0 ]]; then
    echo "test.sh: $failures failure(s)" >&2
    exit 1
fi
echo "test.sh: green"
