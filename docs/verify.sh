#!/usr/bin/env bash
# The Book of CkLang, verified. Every DELIVERED claim in docs/*.md exists here as
# a runnable project plus the outcome it must produce (Law 3: prose stating
# behaviour is not a claim).
#
# A chapter says `record Boxed` is 9 bytes. This runs `ckc sizes` and reads the
# line. When the compiler changes, the book fails to build rather than quietly
# becoming a brochure.
#
#   usage:  scripts/test-docs.sh                  (builds ckc, then runs this)
#           docs/verify.sh                        (a `ckc` must already exist)
#
# Each docs/examples/<name>/expect holds one expectation per line:
#
#     check clean              `ckc check` must report the project clean
#     check E0146              `ckc check` output must contain this substring
#     sizes <substring>        `ckc sizes` output must contain this substring
#     outcome <substring>      `ckc outcome` row must contain this substring
#
# `#` lines are comments naming the chapter the fixture is cited from.
#
# NOTE — a fixture may pin a DESIGNED gap (`for_does_not_lower` does). Those
# fixtures FAIL when the gap CLOSES, which is the point: the chapter that
# documents the gap is then wrong and must be edited in the same commit.
set -uo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/.." && pwd)"

# THIS REPO'S COMPILER AND THIS REPO'S ORACLE — never the sibling's. The book
# describes what `ckc` does, so it is gated by the `ckc` this tree builds
# against the stdlib this tree owns (CLAUDE.md §6: "the oracles here answer to
# this one"). A cross-repo `--stdlib` would make a green here a statement about
# a checkout nobody in this repo controls.
#
# Absolute, both of them: a relative path does not survive a `cd`, ckc then
# fails to find the stdlib, and every expectation matches nothing — a gate
# lying in the reassuring direction.
CKC="${CKC:-$root/src/rust/target/bootstrap/ckc}"
STDLIB="${CK_STDLIB:-$root/tests/corpus/stdlib}"

[ -x "$CKC" ] || {
  echo "verify: no compiler at $CKC" >&2
  echo "  build it first:  scripts/test-docs.sh" >&2
  exit 2
}
[ -d "$STDLIB" ] || { echo "verify: no stdlib at $STDLIB" >&2; exit 2; }
CKC="$(cd "$(dirname "$CKC")" && pwd)/$(basename "$CKC")"
STDLIB="$(cd "$STDLIB" && pwd)"

# The machine is shared with sibling agents and carries a degraded core: every
# sustained workload runs on the rotating mask, computed here rather than by a
# wrapper nobody remembers to go through.
run() { "$@"; }
if [ -r "$root/scripts/lib/rotate-cpus.sh" ]; then
  # shellcheck source=/dev/null
  . "$root/scripts/lib/rotate-cpus.sh"
  # A refusal here is not advisory: a degraded core back online invalidates
  # every number this script would go on to read.
  refuse_if_bad_cpus_online "docs/verify.sh" || exit $?
  compute_rotating_mask                       # sets cpu_list
  run() { taskset -c "$cpu_list" "$@"; }
fi

pass=0; fail=0; failed=()

for dir in "$here"/examples/*/; do
  name="$(basename "$dir")"
  [ -r "$dir/expect" ] || { echo "MISSING EXPECT  $name" >&2; fail=$((fail+1)); failed+=("$name"); continue; }

  declare -A out=()
  while IFS= read -r line; do
    case "$line" in ''|'#'*) continue ;; esac
    verb="${line%% *}"; want="${line#* }"

    if [ -z "${out[$verb]+set}" ]; then
      out[$verb]="$(run "$CKC" "$verb" "$dir" --stdlib "$STDLIB" 2>&1)"
    fi

    if [ "$want" = clean ]; then
      case "${out[$verb]}" in
        *"is clean"*) pass=$((pass+1)) ;;
        *) echo "FAIL  $name: \`$verb\` is not clean"; echo "${out[$verb]}" | head -6 | sed 's/^/      /'
           fail=$((fail+1)); failed+=("$name") ;;
      esac
    elif [[ "${out[$verb]}" == *"$want"* ]]; then
      pass=$((pass+1))
    else
      echo "FAIL  $name: \`$verb\` output does not contain:"
      echo "      $want"
      fail=$((fail+1)); failed+=("$name")
    fi
  done < "$dir/expect"
  unset out
done

echo
echo "the book: $pass expectation(s) held, $fail failed"
if [ "$fail" -gt 0 ]; then
  printf 'fixtures needing attention: %s\n' "$(printf '%s\n' "${failed[@]}" | sort -u | tr '\n' ' ')"
  echo 'A failure here means a chapter states something the compiler does not do.'
  echo 'Fix the compiler, or fix the chapter. Never lower the expectation.'
  exit 1
fi
