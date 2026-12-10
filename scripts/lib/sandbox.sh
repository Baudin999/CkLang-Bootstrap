# shellcheck shell=bash
# The container that runs ckc and every program it links, so no test program runs on the host. Sourced by
# scripts/test.sh and scripts/book-run.sh, never run. The caller sets root, the repo's root, and cpu_list, the CPUs it
# runs on, before it calls a function here.

# The ckc the Release build makes, the one ckc ships as: scripts/deploy-local.sh publishes the Release build.
sandbox_ckc() {
    echo "$root/src/CkLang.CLI/bin/Release/net10.0/ckc"
}

# sandbox_image <label> <var>
# Sets <var> to the image of scripts/cktest.Dockerfile. The image is tagged with its Dockerfile's hash: built once, and
# again only when the Dockerfile changes. Without docker or the image it prints why <label> refuses and returns 1.
sandbox_image() {
    local dockerfile="$root/scripts/cktest.Dockerfile" tag
    tag="ckc-cktest:$(sha256sum "$dockerfile" | cut -c1-12)"
    if ! docker image inspect "$tag" >/dev/null 2>&1; then
        if ! taskset -c "$cpu_list" docker build -q -t "$tag" -f "$dockerfile" "$root/scripts" >/dev/null; then
            echo "$1: REFUSING, no docker or no image $tag; no test program runs on the host" >&2
            return 1
        fi
    fi
    printf -v "$2" '%s' "$tag"
}

# sandbox_run <image> <scratch> [-e <name>=<value>]... -- <arg>...
# Runs <scratch>/inside.sh in one throwaway container of <image> with the <arg>s, and returns its status. The container
# has no network, a read-only root and read-only mounts of ckc at /ckc, tests at /tests, book at /book and <scratch> at
# /scratch, but for <scratch>/out at /out, the one it writes its results to. Its /tmp and /dev/shm are tmpfs that may
# execute the binaries ckc links. dockerd starts the container, so taskset does not reach it; --cpuset-cpus keeps it on
# the caller's CPUs. Each `-e` sets one more variable of its environment.
sandbox_run() {
    local image="$1" scratch="$2" ckc
    local environment=(-e DOTNET_EnableDiagnostics=0)
    shift 2
    while [[ "$1" == -e ]]; do
        environment+=(-e "$2")
        shift 2
    done
    shift
    ckc="$(sandbox_ckc)"
    mkdir -p "$scratch/out"
    docker run --rm --network none --read-only --cpuset-cpus "$cpu_list" \
        --memory 2g --pids-limit 256 --user "$(id -u):$(id -g)" \
        --tmpfs /tmp:rw,exec,size=256m --tmpfs /dev/shm:rw,exec,size=256m "${environment[@]}" \
        -v "$(dirname "$ckc"):/ckc:ro" -v "$root/tests:/tests:ro" -v "$root/book:/book:ro" -v "$scratch:/scratch:ro" \
        -v "$scratch/out:/out" "$image" sh /scratch/inside.sh "$@"
}
