#!/usr/bin/env bash
# Stamp extension.toml's grammar `rev` with the repo's current HEAD commit.
# Zed fetches the grammar from the local clone at that exact commit, so run
# this AFTER committing any change under editors/tree-sitter-cklang/, then
# reinstall the dev extension (zed: install dev extension).
set -euo pipefail
cd "$(dirname "$0")"
rev="$(git -C ../.. rev-parse HEAD)"
if ! git -C ../.. ls-tree -d "$rev" -- editors/tree-sitter-cklang >/dev/null 2>&1 \
   || [ -z "$(git -C ../.. ls-tree "$rev" -- editors/tree-sitter-cklang)" ]; then
  echo "error: commit $rev does not contain editors/tree-sitter-cklang — commit the grammar first" >&2
  exit 1
fi
sed -i "s/^rev = .*/rev = \"$rev\"/" extension.toml
echo "grammar rev -> $rev"
