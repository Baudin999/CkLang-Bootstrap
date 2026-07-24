#!/usr/bin/env bash
# QUALITY GATE — the CkLang tree-sitter grammar must parse the ENTIRE corpus
# (root stdlib .ck/.ckh, tests/corpus/**) with ZERO error nodes, and the
# highlight query must compile against the generated grammar.
#
# Exit code: 0 only when every file parses clean AND the query compiles.
# Wire this into pre-commit and CI; it is the contract that editor support
# never drifts behind the language surface.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
cd "$here"

command -v tree-sitter >/dev/null || { echo "tree-sitter CLI not found" >&2; exit 2; }

tree-sitter generate
tree-sitter build >/dev/null 2>&1 || tree-sitter build

mapfile -t files < <(cd "$root" && find tests/corpus . -maxdepth 1 -name '*.ck' -o -name '*.ckh' 2>/dev/null | grep -v worktrees; cd "$root" && find tests/corpus -name '*.ck' -o -name '*.ckh' | grep -v worktrees)
# dedupe
mapfile -t files < <(printf '%s\n' "${files[@]}" | sed 's#^\./##' | sort -u)

fail=0
for f in "${files[@]}"; do
  if ! tree-sitter parse --quiet "$root/$f" >/dev/null 2>&1; then
    echo "PARSE ERROR: $f"
    tree-sitter parse "$root/$f" 2>/dev/null | grep -oE '\((ERROR|MISSING)[^)]*' | head -3 | sed 's/^/    /'
    fail=$((fail+1))
  fi
done

# the highlight query must compile against the current grammar
if ! tree-sitter query queries/highlights.scm "$root/tests/corpus/counter_inc/Counter.ck" >/dev/null 2>&1; then
  echo "QUERY ERROR: queries/highlights.scm does not compile against the grammar"
  tree-sitter query queries/highlights.scm "$root/tests/corpus/counter_inc/Counter.ck" 2>&1 | head -5 | sed 's/^/    /'
  fail=$((fail+1))
fi

echo "checked ${#files[@]} files, $fail failing"
[ "$fail" -eq 0 ]
