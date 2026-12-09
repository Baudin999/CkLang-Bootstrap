#!/usr/bin/env bash
# Serve the book of CkLang and the ckc to download at https://home.baudin.nl/cklang-book/.
#
#   scripts/deploy-book.sh
#
# It builds the archive with scripts/book-archive.sh, which proves it in a fresh container, and renders the book with
# src/CkLang.Book, its front page linking the archive and the commit both were built from. A tree with any change
# not committed is refused, so that commit is what the reader gets.
#
# The elitedesk ends TLS for home.baudin.nl and passes it to the Pi over plain HTTP, so this touches only the Pi: the
# files and one route in its Caddyfile, placed before the handle that proxies home.baudin.nl to its app. The route goes
# in once, validated before the reload; a second run only replaces the files.
#
# Each run unpacks into its own folder under /opt/apps/cklang-book-releases, and /opt/apps/cklang-book is a symlink to
# the live one. The switch is one rename, so no request ever finds the site missing. When a check fails after the
# switch, the symlink goes back to the release before. The live release and the one before it are kept; older ones go
# after a green run.
set -euo pipefail

host="${CKLANG_BOOK_HOST:-pi-server}"
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/.." && pwd)"
release="$(date +%Y%m%d-%H%M%S)"
archive="ckc-linux-x64.tar.gz"

if [[ -n "$(git -C "$root" status --porcelain)" ]]; then
    echo "deploy-book.sh: the tree has changes not committed; the site names the commit it was built from" >&2
    exit 1
fi
commit="$(git -C "$root" rev-parse --short HEAD)"

stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT

"$here/book-archive.sh" "$stage"

echo "== render"
# The user starts the deploy himself, so dotnet takes no build slot: it runs niced on the E-cores, with nothing that
# outlives it. mise puts the SDK first on PATH.
dotnet=(nice -n 19 taskset -c 16-31 mise exec -- dotnet)
"${dotnet[@]}" build "$root/src/CkLang.Book" -v:q -nologo -m:2 -nodeReuse:false -p:UseSharedCompilation=false
"${dotnet[@]}" "$root/src/CkLang.Book/bin/Debug/net10.0/ckbook.dll" "$root/book" "$stage/site" \
    --download "$archive" --commit "$commit"
mv "$stage/$archive" "$stage/site/$archive"
# The whole book as one markdown file, its chapters in the order SUMMARY.md lists them, for a reader or a tool that
# wants it in one piece.
book="cklang-book.md"
chapters=()
while read -r chapter; do
    chapters+=("$root/book/src/$chapter")
done < <(grep -o '([^)]*\.md)' "$root/book/src/SUMMARY.md" | tr -d '()')
[[ ${#chapters[@]} -gt 0 ]] || { echo "deploy-book.sh: SUMMARY.md lists no chapter" >&2; exit 1; }
for chapter in "${chapters[@]}"; do
    cat "$chapter"
    echo
done > "$stage/site/$book"
# The chapters' pages, each checked after the switch; the front page is checked as the folder.
pages=()
for page in "$stage/site"/*.html; do
    [[ "$page" == */index.html ]] || pages+=("$(basename "$page")")
done

echo "files: the site of $commit to $host:/opt/apps/cklang-book-releases/$release"
tar -C "$stage/site" -cf - . | ssh "$host" 'sudo bash -c "
set -euo pipefail
rm -rf /opt/apps/cklang-book-releases/incoming
mkdir -p /opt/apps/cklang-book-releases/incoming
tar --no-same-owner -C /opt/apps/cklang-book-releases/incoming -xf -
"'

# The release name and the pages are meant to expand here, on this side.
# shellcheck disable=SC2029
ssh "$host" "sudo bash -s -- $release $archive $book ${pages[*]}" <<'REMOTE'
set -euo pipefail
release="$1"
archive="$2"
book="$3"
shift 3
releases=/opt/apps/cklang-book-releases
live=/opt/apps/cklang-book
caddyfile=/etc/caddy/Caddyfile

chmod -R a+rX "$releases/incoming"
mv "$releases/incoming" "$releases/$release"

previous="$(readlink "$live" || true)"
ln -sfn "$releases/$release" "$live.next"
mv -T "$live.next" "$live"
echo "files: $live now points to $release"

if grep -q 'handle_path /cklang-book/\*' "$caddyfile"; then
    echo "route: /cklang-book/ is already in $caddyfile"
else
    staged="$(mktemp)"
    trap 'rm -f "$staged"' EXIT
    # Inside the home.baudin.nl block, put the route before its catch-all handle.
    awk '
        $0 == "http://home.baudin.nl {" { home = 1 }
        home && $0 == "}" { home = 0 }
        home && !placed && $0 == "    handle {" {
            print "    # cklang-book: the book of CkLang and the ckc to download, static, public."
            print "    redir /cklang-book /cklang-book/"
            print "    handle_path /cklang-book/* {"
            print "        root * /opt/apps/cklang-book"
            print "        file_server"
            print "    }"
            placed = 1
        }
        { print }
        END { if (!placed) exit 1 }
    ' "$caddyfile" > "$staged" || {
        echo "error: no catch-all handle inside http://home.baudin.nl in $caddyfile; nothing changed" >&2
        exit 1
    }
    caddy validate --adapter caddyfile --config "$staged"
    backup="$caddyfile.bak-$(date +%Y%m%d-%H%M%S)"
    cp -p "$caddyfile" "$backup"
    install -m 644 "$staged" "$caddyfile"
    systemctl reload caddy
    echo "route: /cklang-book/ added to $caddyfile, the old file kept as $backup"
fi

status() {
    curl -s -o /dev/null -w '%{http_code}' -H 'Host: home.baudin.nl' "http://127.0.0.1$1"
}

checks=("/cklang-book/ 200" "/cklang-book 302" "/cklang-book/style.css 200" "/cklang-book/$archive 200" "/cklang-book/$book 200")
for page in "$@"; do
    checks+=("/cklang-book/$page 200")
done

failed=0
for check in "${checks[@]}"; do
    read -r path want <<< "$check"
    got="$(status "$path")"
    echo "check: home.baudin.nl$path answers $got, wants $want"
    if [ "$got" != "$want" ]; then
        failed=1
    fi
done

app="$(status /)"
echo "check: home.baudin.nl/ answers $app from its app"
case "$app" in
    5*|000) failed=1 ;;
esac

if [ "$failed" = 1 ]; then
    if [ -n "$previous" ]; then
        ln -sfn "$previous" "$live.next"
        mv -T "$live.next" "$live"
        echo "rollback: $live points to $previous again; $release is kept to look at" >&2
    fi
    exit 1
fi

for old in "$releases"/*; do
    if [ "$old" = "$releases/$release" ] || [ "$old" = "$previous" ]; then
        continue
    fi
    rm -rf "$old"
done
REMOTE

echo "served: https://home.baudin.nl/cklang-book/ with ckc $commit, the whole book at https://home.baudin.nl/cklang-book/$book"
