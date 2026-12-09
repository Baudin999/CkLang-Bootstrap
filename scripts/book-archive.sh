#!/usr/bin/env bash
# Build the ckc a reader of the book downloads, and prove it runs where nothing of this repo exists.
#
#   scripts/book-archive.sh <output dir>
#
# It publishes src/CkLang.CLI with Native AOT for linux-x64 through scripts/dotnet-guard.sh and packs
# <output dir>/ckc-linux-x64.tar.gz, which unpacks to one folder:
#
#   ckc/ckc             the launcher: it adds --stdlib with the stdlib beside it unless the command names one
#   ckc/bin/ckc         the compiler, one native binary
#   ckc/bin/ck_start.s  the crt, which ckc assembles from its own folder at link time
#   ckc/stdlib/         tests/stdlib
#
# The publish asks for invariant globalization, so the binary needs no ICU. A reader's machine needs Linux on x86-64
# with glibc, and GNU binutils for the `as` and `ld` ckc runs.
#
# The proof: in a container of scripts/reader.Dockerfile, with no network and nothing of this repo but the archive and
# one listing, it types the install commands book/src/02-getting-started.md shows and runs the listing `hello`. The
# run must write the lines and exit with the Int its Main.ck pins. ckc links and runs each program in /dev/shm, so the
# container's /dev/shm allows exec, as a desktop's does and docker's default does not. A failed proof exits 1 and the
# archive is not kept.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/.." && pwd)"
[[ $# -eq 1 ]] || { echo "usage: scripts/book-archive.sh <output dir>" >&2; exit 2; }
mkdir -p "$1"
out="$(cd "$1" && pwd)"
name="ckc-linux-x64.tar.gz"
listing="$root/book/listings/02-getting-started/hello"

stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT

echo "== publish (Native AOT)"
DOTNET_GUARD_TIMEOUT=1800 "$here/dotnet-guard.sh" publish "$root/src/CkLang.CLI" -c Release -r linux-x64 \
    -p:PublishAot=true -p:InvariantGlobalization=true -o "$stage/publish" -nologo -v:q
[[ -x "$stage/publish/ckc" ]] || { echo "book-archive.sh: no ckc after the publish" >&2; exit 1; }

echo "== archive"
mkdir -p "$stage/ckc/bin"
cp "$stage/publish/ckc" "$stage/publish/ck_start.s" "$stage/ckc/bin/"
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

# The lines between `set -e` and the PATH are the install commands the chapter shows, as a reader types them in the
# folder the archive was downloaded to. The run holds the machine's build lock, as every test run does, unless the
# caller holds it already, and dockerd keeps it on the E-cores.
# shellcheck source=lib/rotate-cpus.sh
. "$here/lib/rotate-cpus.sh"
lock=(flock "$BUILD_LOCK")
if [[ -n "${CK_BUILD_LOCK_HELD:-}" ]]; then
    lock=()
fi
status=0
proof="$("${lock[@]}" docker run --rm --network none --read-only --cpuset-cpus 16-31 --memory 2g --pids-limit 256 \
    --tmpfs /root:rw,exec,size=256m --tmpfs /tmp:rw,exec,size=256m --tmpfs /dev/shm:rw,exec,size=256m -e HOME=/root -w /root \
    -v "$stage/$name:/download/$name:ro" -v "$listing:/listing:ro" "$image" \
    bash -c 'cp /download/ckc-linux-x64.tar.gz . && cp -r /listing hello
        set -e
        mkdir -p ~/.local/share ~/.local/bin
        tar -xzf ckc-linux-x64.tar.gz -C ~/.local/share
        ln -sf ~/.local/share/ckc/ckc ~/.local/bin/ckc
        export PATH="$HOME/.local/bin:$PATH"
        set +e
        ckc run hello 2>/tmp/report
        echo "@exit $?"
        cat /tmp/report >&2')" || status=$?
[[ "$status" -eq 0 ]] || { echo "book-archive.sh: the install failed in the container, status $status" >&2; exit 1; }

pin="$(grep -E '^// returns: -?[0-9]+$' "$listing/Main.ck" | sed 's|^// returns: ||')"
want_exit=$((pin & 255))
want_out="$(grep -E '^// prints:( |$)' "$listing/Main.ck" | sed -E 's|^// prints: ?||' || true)"
got_exit="$(grep '^@exit ' <<<"$proof" | cut -d' ' -f2 || true)"
got_out="$(grep -v '^@exit ' <<<"$proof" || true)"
if [[ "$got_exit" != "$want_exit" || "$got_out" != "$want_out" ]]; then
    echo "book-archive.sh: hello exits ${got_exit:-nothing} and writes \`$got_out\`, not $want_exit and \`$want_out\` as it pins" >&2
    exit 1
fi
echo "proof: hello wrote its pinned lines and exited $got_exit in a fresh container"

mv "$stage/$name" "$out/$name"
echo "archive: $out/$name"
