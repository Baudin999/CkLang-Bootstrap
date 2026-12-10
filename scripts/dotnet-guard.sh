#!/usr/bin/env bash
# Run dotnet on the E-cores only, niced, without waiting on any other build.
#
#   scripts/dotnet-guard.sh build src/CkLang.slnx
#
# Why. This machine's i9-14900KS has already lost a P-core pair (CPUs 8 and 9)
# to 13th/14th-gen voltage degradation, which sustained load on the P-cores
# (0-15) causes. The E-cores run on a lower rail. See cpu_broken.md.
#
# It takes no lock and no build slot, so every agent builds at once and none
# waits (owner, 2026-12-10). build, test and publish get two MSBuild nodes, no node
# reuse and no shared compiler server, so nothing outlives the command and
# nothing escapes the pin. A gate leg that computed the rotating mask passes it
# in CK_CPU_LIST; otherwise the pin is every E-core.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"

# shellcheck source=lib/rotate-cpus.sh
. "$here/lib/rotate-cpus.sh"
refuse_if_bad_cpus_online "dotnet-guard"

cpus="${CK_CPU_LIST:-16-31}"
limit="${DOTNET_GUARD_TIMEOUT:-600}"

extra=()
case "${1:-}" in
    build | test | publish) extra=(-m:2 -nodeReuse:false -p:UseSharedCompilation=false) ;;
esac

nice_build
exec nice -n 19 taskset -c "$cpus" timeout "$limit" dotnet "$@" "${extra[@]}"
