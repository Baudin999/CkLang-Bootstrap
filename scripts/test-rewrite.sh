#!/usr/bin/env bash
# The gate for the C# rewrite of ckc on the `rewrite` branch.
#
#   scripts/test-rewrite.sh
#
# It builds src/CkLang.slnx, runs cka over src/ against src/architecture.toml,
# holds src/CkLang.Compiler to its layer order (scripts/check-layers.sh),
# holds each concept to its one owner (scripts/check-owners.sh),
# checks the parse round trip of every stdlib unit and of every source file in
# the green examples, and
# holds each green example to its expect file. A green example lives in
# tests/examples/<name>. Any failure exits 1 and names what failed.
#
# Each expect line is `<verb> <substring>`: the output of `ckc <verb> <dir>`
# must contain the substring. The verbs are `check` (`clean` stands for
# `is clean`) and `memory`, the layout of every record, local, function region
# and the image. `outcome` is answered by `ckc run` and its stderr report:
# `outcome runs: N` holds when the report says `exit N`, and
# `outcome typecheck: <code>` holds when the build fails with that code.
# A raise is pinned as `outcome runs: 101`.
#
# GREEN_EXAMPLES only grows: an example joins in the commit that makes it pass.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/.." && pwd)"

GREEN_EXAMPLES=(
    with_mut_local
    layout_person
    list_writes_append_or_overwrite
    list_append_past_the_capacity_refuses
    list_read_past_length
    narrowing_past_the_byte_raises
    assoc
    string_indexes_like_a_list
)

CKC="$root/src/CkLang.CLI/bin/Debug/net10.0/ckc"
STDLIB="$root/tests/stdlib"

# Without its contract cka falls back to a built-in default and can report
# green against rules nobody chose, so a missing contract stops the gate.
[[ -f "$root/src/architecture.toml" ]] ||
    { echo "test-rewrite: no src/architecture.toml, the contract cka gates against" >&2; exit 1; }

# shellcheck source=lib/rotate-cpus.sh
. "$here/lib/rotate-cpus.sh"
refuse_if_bad_cpus_online "test-rewrite" || exit $?
compute_rotating_mask # sets cpu_list and takes the build lock
run() { taskset -c "$cpu_list" "$@"; }

example_dir() { echo "$root/tests/examples/$1"; }

failures=0
fail() {
    echo "FAIL  $*" >&2
    failures=$((failures + 1))
}

# Answers an `outcome` expect line from `ckc run`: prints what was checked and
# returns 1 when the run disagrees. $1 = the example's directory, $2 = the line
# after `outcome `.
run_outcome() {
    local output report
    output="$(run "$CKC" run "$1" --stdlib "$STDLIB" 2>&1 >/dev/null)" || true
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
        *)
            echo "\`outcome $2\` has no mapping to the run report"
            return 1
            ;;
    esac
}

echo "== build"
CK_CPU_LIST="$cpu_list" "$here/dotnet-guard.sh" build "$root/src/CkLang.slnx" -warnaserror -v:q -nologo ||
    { echo "test-rewrite: the build is red" >&2; exit 1; }
[[ -x "$CKC" ]] || { echo "test-rewrite: no ckc at $CKC after the build" >&2; exit 1; }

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
# Only a program that checks clean has a whole tree to print back. An example
# pinned to a parse refusal, such as `assoc` and its E0146, has none.
for name in "${GREEN_EXAMPLES[@]}"; do
    grep -qx 'check clean' "$(example_dir "$name")/expect" || continue
    for file in "$(example_dir "$name")"/*.ck; do
        run "$CKC" roundtrip "$file" --stdlib "$STDLIB" || fail "$name: $(basename "$file") does not round-trip"
    done
done

echo "== examples"
for name in "${GREEN_EXAMPLES[@]}"; do
    dir="$(example_dir "$name")"
    while IFS= read -r line; do
        case "$line" in '' | '#'*) continue ;; esac
        verb="${line%% *}"
        want="${line#* }"
        if [[ "$verb" == outcome ]]; then
            if out="$(run_outcome "$dir" "$want")"; then
                echo "ok    $name: run $(head -n 1 <<<"$out")"
            else
                fail "$name: \`run\` does not answer \`$line\`:"
                echo "$out" | head -7 | sed 's/^/      /' >&2
            fi
            continue
        fi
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
