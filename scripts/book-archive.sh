#!/usr/bin/env bash
# Build the ckc a reader of the book downloads, and prove it runs where nothing of this repo exists.
#
#   scripts/book-archive.sh <output dir>
#
# It publishes src/CkLang.CLI with Native AOT for linux-x64, niced on the E-cores, and packs
# <output dir>/ckc-linux-x64.tar.gz, which unpacks to one folder:
#
#   ckc/ckc             the launcher: it adds --stdlib with the stdlib beside it unless the command names one
#   ckc/bin/ckc         the compiler, one native binary
#   ckc/bin/ck_start.s  the crt, which ckc assembles from its own folder at link time
#   ckc/bin/web/        the page `ckc ide` serves, which ckc reads from its own folder
#   ckc/stdlib/         tests/stdlib
#
# src/CkLang.CLI publishes with invariant globalization, so the binary needs no ICU. A reader's machine needs Linux on
# x86-64 with glibc, and GNU binutils for the `as` and `ld` ckc runs.
#
# The proof: in a container of scripts/reader.Dockerfile, with no network and nothing of this repo but the archive and
# one listing, it runs the install commands book/src/02-getting-started.md shows. They are the `sh` block under
# `### Download`, read from the chapter: every line after its `curl` line, run in the folder that line downloads the
# archive to, with the archive already there. Then it runs the listing `hello`, which must write the lines and exit
# with the Int its Main.ck pins. ckc links and runs each program in /dev/shm, so the container's /dev/shm allows exec,
# as a desktop's does and docker's default does not. A failed proof exits 1 and the archive is not kept.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/.." && pwd)"
[[ $# -eq 1 ]] || { echo "usage: scripts/book-archive.sh <output dir>" >&2; exit 2; }
mkdir -p "$1"
out="$(cd "$1" && pwd)"
name="ckc-linux-x64.tar.gz"
listing="$root/book/listings/02-getting-started/hello"
chapter="$root/book/src/02-getting-started.md"

# shellcheck source=lib/pins.sh
. "$here/lib/pins.sh"
stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT
mkdir "$stage/pins"
read -r count pin < <(pins "$stage/pins" "$listing/Main.ck")
[[ "$count" -eq 1 ]] || { echo "book-archive.sh: $listing/Main.ck has no one pin to hold" >&2; exit 1; }

# The chapter's install commands: the first `sh` block after `### Download`, from its `curl` line on.
awk '
    $0 == "### Download" { section = 1; next }
    section && !inside && /^#/ { exit }
    section && !inside && $0 == "```sh" { inside = 1; next }
    inside && $0 == "```" { exit }
    inside { print }
' "$chapter" >"$stage/block"
curl_line="$(grep -m1 '^curl ' "$stage/block" || true)"
if [[ -z "$curl_line" ]]; then
    echo "book-archive.sh: $chapter shows no \`sh\` block with a curl line under \`### Download\`" >&2
    exit 1
fi
if [[ "$(basename "${curl_line##* }")" != "$name" ]]; then
    echo "book-archive.sh: the chapter downloads \`${curl_line##* }\`, not $name" >&2
    exit 1
fi
awk 'after { print } /^curl / { after = 1 }' "$stage/block" >"$stage/install.sh"
if [[ ! -s "$stage/install.sh" ]]; then
    echo "book-archive.sh: the chapter's \`sh\` block under \`### Download\` has no command after its curl line" >&2
    exit 1
fi

echo "== publish (Native AOT)"
# The user starts the deploy himself, so dotnet takes no build slot: it runs niced on the E-cores, with nothing that
# outlives it. mise puts the SDK first on PATH.
nice -n 19 taskset -c 16-31 mise exec -- dotnet publish "$root/src/CkLang.CLI" -c Release -r linux-x64 \
    -p:PublishAot=true -o "$stage/publish" -nologo -v:q -m:2 -nodeReuse:false -p:UseSharedCompilation=false
[[ -x "$stage/publish/ckc" ]] || { echo "book-archive.sh: no ckc after the publish" >&2; exit 1; }

echo "== archive"
mkdir -p "$stage/ckc/bin"
cp -r "$stage/publish/ckc" "$stage/publish/ck_start.s" "$stage/publish/web" "$stage/ckc/bin/"
cp -r "$root/tests/stdlib" "$stage/ckc/stdlib"
cat >"$stage/ckc/ckc" <<'LAUNCHER'
#!/usr/bin/env bash
# Runs the ckc beside this launcher with the stdlib beside it, unless the command names a --stdlib.
home="$(dirname "$(readlink -f "$0")")"
for arg in "$@"; do
    [[ "$arg" == --stdlib ]] && exec "$home/bin/ckc" "$@"
done
exec "$home/bin/ckc" "$@" --stdlib "$home/stdlib"
LAUNCHER
chmod +x "$stage/ckc/ckc"
tar -C "$stage" --owner=0 --group=0 -czf "$stage/$name" ckc

echo "== proof"
image="ckc-reader:$(sha256sum "$here/reader.Dockerfile" | cut -c1-12)"
docker image inspect "$image" >/dev/null 2>&1 ||
    docker build -q -t "$image" -f "$here/reader.Dockerfile" "$here" >/dev/null ||
    { echo "book-archive.sh: no docker or no image $image; the archive is not proven" >&2; exit 1; }

# The user starts the run himself, so it takes no build slot and never waits; dockerd keeps it on the E-cores.
status=0
proof="$(docker run --rm --network none --read-only --cpuset-cpus 16-31 --memory 2g --pids-limit 256 \
    --tmpfs /root:rw,exec,size=256m --tmpfs /tmp:rw,exec,size=256m --tmpfs /dev/shm:rw,exec,size=256m -e HOME=/root -w /root \
    -v "$stage/$name:/download/$name:ro" -v "$stage/install.sh:/proof/install.sh:ro" -v "$listing:/listing:ro" "$image" \
    bash -c 'cp /download/* . && cp -r /listing hello
        bash -e /proof/install.sh >&2 || exit 1
        export PATH="$HOME/.local/bin:$PATH"
        ckc run hello >/tmp/stdout 2>/tmp/report
        echo "@exit $?"
        echo "@out $(base64 -w0 /tmp/stdout)"
        cat /tmp/report >&2')" || status=$?
[[ "$status" -eq 0 ]] || { echo "book-archive.sh: the chapter's install commands failed in the container" >&2; exit 1; }

exit_status "$pin" want_exit
want_out="$(base64 -w0 "$stage/pins/1")"
got_exit="$(grep '^@exit ' <<<"$proof" | cut -d' ' -f2 || true)"
got_out="$(grep '^@out ' <<<"$proof" | cut -d' ' -f2 || true)"
if [[ "$got_exit" != "$want_exit" || "$got_out" != "$want_out" ]]; then
    echo "book-archive.sh: hello exits ${got_exit:-nothing} and writes \`$(base64 -d <<<"$got_out")\`, not $want_exit and the lines it pins" >&2
    exit 1
fi
echo "proof: the chapter's install commands ran, and hello wrote its pinned lines and exited $got_exit in a fresh container"

mv "$stage/$name" "$out/$name"
echo "archive: $out/$name"
