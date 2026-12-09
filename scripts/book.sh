#!/usr/bin/env bash
# Render the book of CkLang to HTML and serve it on localhost.
#
#   scripts/book.sh [port]
#
# src/CkLang.Book renders book/src into book/book, which .gitignore keeps out of git: a front page with
# the contents and one page per chapter SUMMARY.md links. The build and the render go through scripts/dotnet-guard.sh.
# The server serves the folder as it stands, so run the script again after a chapter changes.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/.." && pwd)"
port="${1:-8000}"
site="$root/book/book"

"$here/dotnet-guard.sh" build "$root/src/CkLang.Book" -v:q -nologo
rm -rf "$site"
"$here/dotnet-guard.sh" "$root/src/CkLang.Book/bin/Debug/net10.0/ckbook.dll" "$root/book" "$site"

echo "reading: http://localhost:$port/"
exec python3 -m http.server --bind 127.0.0.1 --directory "$site" "$port"
