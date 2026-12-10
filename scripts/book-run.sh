#!/usr/bin/env bash
# Run the programs of tests/corpus the book shows a run of, and hold what each prints to the book.
#
#   scripts/book-run.sh
#
# scripts/test.sh compiles every program of tests/corpus and runs its tests, but runs no main of it: a corpus program is
# an example, and some run for seconds. An agent that works on the book runs this script instead. It reads every
# `output <listing> run` block of book/src whose listing links into tests/corpus, as book/README.md defines, runs
# `ckc run <listing>` for it in the listing's chapter folder, and holds the run's stdout to the block's body, byte for
# byte. The run's exit status is not held: a corpus program pins nothing, and its tests say what main must do. A corpus
# program needs no console input, so every run ends on its own. Any failure exits 1 and names the block.
#
# ckc builds as the gate builds it, through scripts/dotnet-guard.sh, and the runs go in the gate's container,
# scripts/lib/sandbox.sh, on the E-cores, so no program runs on the host.
set -euo pipefail

[[ $# -eq 0 ]] || { echo "usage: scripts/book-run.sh" >&2; exit 2; }

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/.." && pwd)"

# shellcheck source=lib/rotate-cpus.sh
. "$here/lib/rotate-cpus.sh"
# shellcheck source=lib/fences.sh
. "$here/lib/fences.sh"
# shellcheck source=lib/sandbox.sh
. "$here/lib/sandbox.sh"
refuse_if_bad_cpus_online "book-run.sh" || exit $?
compute_rotating_mask # sets cpu_list and nices the script

sandbox_image "book-run.sh" image || exit 1
CKC="$(sandbox_ckc)"

echo "== build"
CK_CPU_LIST="$cpu_list" "$here/dotnet-guard.sh" build "$root/src/CkLang.CLI" -c Release -warnaserror -v:q -nologo ||
    { echo "book-run.sh: the build is red" >&2; exit 1; }
[[ -x "$CKC" ]] || { echo "book-run.sh: no ckc at $CKC after the build" >&2; exit 1; }

scratch="$(mktemp -d)"
trap 'rm -rf "$scratch"' EXIT
mkdir -p "$scratch/fences"
(cd "$root" && fences "$scratch/fences" book/src/*.md) >"$scratch/fences.tsv"

# Each `run` block of a listing that links into tests/corpus: its number, its place, and the folder and the path ckc
# runs it from.
corpus="$(realpath "$root/tests/corpus")"
places=()
blocks=()
while IFS=$'\t' read -r n place info; do
    read -r kind target verb args <<<"$info"
    [[ "$kind" == output && "$verb" == run && -z "$args" && "$target" == */* ]] || continue
    [[ -e "$root/book/listings/$target" ]] || continue
    [[ "$(realpath "$root/book/listings/$target")" == "$corpus"/* ]] || continue
    places+=("$place")
    blocks+=("$n")
    echo "$n /book/listings/${target%%/*} ${target#*/}"
done <"$scratch/fences.tsv" >"$scratch/runs"

echo "== runs"
# One `ckc run` after another: each writes its stdout and its stderr by the block's number. ckc exits with the
# program's status, which is not held, so the container exits 0 once every run has ended.
cat >"$scratch/inside.sh" <<'INSIDE'
while read -r n dir path; do
    (cd "$dir" && dotnet /ckc/ckc.dll run "$path" --stdlib /tests/stdlib </dev/null >"/out/$n" 2>"/out/$n.err") || true
done </scratch/runs
INSIDE
sandbox_run "$image" "$scratch" --

failures=0
for i in "${!blocks[@]}"; do
    n="${blocks[$i]}"
    if ! cmp -s "$scratch/fences/$n" "$scratch/out/$n"; then
        echo "FAIL  book: ${places[$i]} does not show what its run prints:" >&2
        diff "$scratch/fences/$n" "$scratch/out/$n" >&2 || true
        cat "$scratch/out/$n.err" >&2 2>/dev/null || true
        failures=$((failures + 1))
    fi
done
echo "book-run: ${#blocks[@]} runs of tests/corpus, $((${#blocks[@]} - failures)) print what the book shows"
if [[ "$failures" -gt 0 ]]; then
    echo "book-run.sh: $failures failure(s)" >&2
    exit 1
fi
echo "book-run.sh: green"
