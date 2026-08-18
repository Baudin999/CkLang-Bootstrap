#!/usr/bin/env bash
# THE run gate for `tests/corpus_test_run/` — every app compiled, every app
# executed, every declared contract reconciled.
#
# SHAPE (lifted from ~/Projects/CkLang's scripts/corpus-selfhost.sh)
#   One compiler build. One container. One `docker exec`. One teardown.
#
#     1. `cargo build -p ckc --profile bootstrap`      — once, optimized
#     2. `docker run` the Alpine engine                — once
#     3. `ckc build <app> -o /work/<app>/<app>`        — N apps, in parallel,
#                                                        on the rotating mask
#     4. ONE `docker exec` runs a batch script         — all N binaries
#     5. reconcile on the host, report everything      — one pass
#     6. `docker rm -f`                                — once
#
#   Nothing is set up or torn down per app. The per-app container round-trip is
#   the cost this shape exists to delete: N execs collapse to one, and every
#   invocation inside the batch is still exactly what a lone `ckc run` does —
#   the app's own cwd, stdin closed, its own binary — so amortizing the
#   round-trip changes no observation. That argument is the sibling repo's and
#   it is the only thing that makes the batch legitimate.
#
# WHY THE `bootstrap` PROFILE, NOT `--release`, NOT `dev`
#   `dev` is a DEBUG build: the gate would measure a compiler nobody ships, and
#   pay ~7x per app to do it (see `[profile.dev]`'s measurements). Plain
#   `--release` drops the 13 `debug_assert` guards and `overflow-checks`, and
#   unchecked overflow in a compiler whose job is Law 1 arithmetic turns a loud
#   refusal into a silent miscompile. `[profile.bootstrap]` is release
#   optimization WITH both guards armed — the profile CLAUDE.md §3 pins, and
#   the only honest one to gate under.
#
# WHAT EVERY APP IS HELD TO
#   Its `run.md` ```run block (exit / stdout / stdout_contains /
#   stderr_contains / binary_max), plus the freestanding invariant applied
#   universally, with nothing to opt out of: no `NEEDED`, no undefined symbol,
#   no `ck_rt` / `printf` / `malloc` / `__libc`, and a binary under the
#   ceiling. Membership is structural — an app is gated because it is a
#   directory here. There is no list and no exclusion.
#
# Usage: scripts/test-corpus-test-run.sh [-v|--verbose] [--keep] [app ...]
#   -v          the phases, every app's verdict, and the per-phase timing.
#               Default is quiet: failures and the total, nothing else — a gate
#               that prints 106 lines when it has nothing to report trains its
#               reader to skim, and a skimmed gate is an unread one.
#   --keep      leave the work dir and container up for inspection
#   app ...     gate only these apps (dev loop); default is every one

set -euo pipefail

REPO_ROOT="$(git rev-parse --show-toplevel)"
CORPUS="$REPO_ROOT/tests/corpus_test_run"
STDLIB="$REPO_ROOT/tests/corpus/stdlib"
CKC="$REPO_ROOT/src/rust/target/bootstrap/ckc"
IMAGE="alpine:3.21"
CONTAINER="ck-corpus-run-$$"
APP_TIMEOUT=60
DEFAULT_BINARY_MAX=$((100 * 1024))
FORBIDDEN_SYMBOLS=(ck_rt printf malloc __libc)

keep=0
verbose=0
# Progress and per-app verdicts are `say`; failures and the verdict line are
# never routed through it. A quiet run still reports everything that is wrong.
say() { [[ "$verbose" == "1" ]] && printf '%s\n' "$*"; return 0; }

while [[ $# -gt 0 ]]; do
    case "$1" in
        -h | --help)
            sed -n '2,/^set -euo/p' "$0" | sed 's/^# \{0,1\}//;$d'
            exit 0
            ;;
        -v | --verbose) verbose=1; shift ;;
        --keep) keep=1; shift ;;
        --) shift; break ;;
        -*) echo "test-corpus-test-run: unknown flag \`$1\`; try -h" >&2; exit 64 ;;
        *) break ;;
    esac
done

# ---- the clock --------------------------------------------------------------
# Milliseconds, because the phases this gate exists to collapse are sub-second:
# a per-app container round-trip is ~30 ms, and a summary that rounds to whole
# seconds cannot show the thing being amortized away.
now_ms() { date +%s%3N; }
since() { printf '%d.%03ds' "$(( ($(now_ms) - $1) / 1000 ))" "$(( ($(now_ms) - $1) % 1000 ))"; }

t_run_start=$(now_ms)

# ---- the machine: one mask, shared with every other gate --------------------
# `cpu_broken.md`: physical core 16 is degraded and PROGRESSIVE. The mask both
# refuses to run when the bad core is back online and excludes one healthy core
# per invocation, round-robin — so the compile pool spreads instead of parking
# on the kernel's favourite core, and the container gets the SAME mask via
# `--cpuset-cpus` rather than helping itself to all 32.
# shellcheck source=lib/rotate-cpus.sh
source "$REPO_ROOT/scripts/lib/rotate-cpus.sh"
refuse_if_bad_cpus_online "test-corpus-test-run"
compute_rotating_mask

# The SAME 12 as `.cargo/config.toml`'s `[build] jobs` and `MAX_SWEEP_WORKERS`:
# one interactive owner, sibling agents, a degraded core. One number, one policy.
workers=12
online=$(echo "$cpu_list" | tr ',' '\n' | grep -c .)
[[ "$online" -lt "$workers" ]] && workers="$online"

say "corpus-test-run: rotation #${rotation_idx} — excluding physical core ${excluded_core}" \
    "(logical:${excluded_cpus}) — ${workers} workers on: ${cpu_list}"

# ---- 1. the compiler: ONE build ---------------------------------------------
say "corpus-test-run: cargo build -p ckc --profile bootstrap"
t_phase=$(now_ms)
taskset -c "$cpu_list" cargo build --manifest-path "$REPO_ROOT/src/rust/Cargo.toml" \
    -p ckc --profile bootstrap --quiet
t_build=$(since "$t_phase")
[[ -x "$CKC" ]] || { echo "corpus-test-run: no ckc at $CKC" >&2; exit 2; }
# `ckc` resolves the freestanding crt beside its own executable (link.rs:41).
[[ -f "$REPO_ROOT/src/rust/target/bootstrap/ck_start.o" ]] ||
    { echo "corpus-test-run: ck_start.o is not beside ckc — rebuild ck_driver" >&2; exit 2; }

# ---- the app set: structural, never a list ----------------------------------
apps=()
if [[ $# -gt 0 ]]; then
    for a in "$@"; do
        [[ -d "$CORPUS/${a##*/}" ]] || { echo "corpus-test-run: no app \`$a\`" >&2; exit 2; }
        apps+=("${a##*/}")
    done
else
    while IFS= read -r d; do apps+=("$(basename "$d")"); done \
        < <(find "$CORPUS" -mindepth 1 -maxdepth 1 -type d | sort)
fi
[[ ${#apps[@]} -gt 0 ]] ||
    { echo "REFUSED: tests/corpus_test_run/ holds no apps — the gate would pass vacuously" >&2; exit 2; }

# ---- 2. the container: ONE setup, ONE teardown ------------------------------
WORK="$(mktemp -d "${TMPDIR:-/tmp}/ck-corpus-run.XXXXXX")"
# shellcheck disable=SC2329  # invoked by `trap teardown EXIT` below.
teardown() {
    local rc=$?
    if [[ "$keep" == "1" ]]; then
        echo "corpus-test-run: --keep — container ${CONTAINER}, work dir ${WORK}" >&2
    else
        docker rm -f "$CONTAINER" >/dev/null 2>&1 || true
        rm -rf "$WORK"
    fi
    exit "$rc"
}
trap teardown EXIT

t_phase=$(now_ms)
docker run -d --rm --name "$CONTAINER" --cpuset-cpus "$cpu_list" \
    -v "$WORK:/work" "$IMAGE" sleep infinity >/dev/null ||
    { echo "corpus-test-run: could not start the $IMAGE engine" >&2; exit 2; }
t_container=$(since "$t_phase")

# ---- 3. compile + link: N apps across the pool ------------------------------
# Each app is built into its OWN subdir of the mount, because the batch runs
# each binary with that subdir as cwd: an app that writes a file writes it in
# its own directory, exactly as the per-app shape gave it for free.
say "corpus-test-run: building ${#apps[@]} apps (${workers}-way)"
# Every value the child needs is a positional parameter, not an inherited
# expansion: the body is single-quoted so `sh` reads it verbatim, and a build
# that silently compiled the empty path would look exactly like a green run.
# shellcheck disable=SC2016  # deliberate: `$1`..`$5` are the CHILD `sh`'s
# positional parameters, bound in the `sh -c ... _ {} ...` call below. Expanding
# them here is exactly the bug this shape avoids.
build_one='
    app="$1"; ckc="$2"; corpus="$3"; stdlib="$4"; work="$5"
    mkdir -p "$work/$app"
    if ! "$ckc" build "$corpus/$app" -o "$work/$app/$app" --stdlib "$stdlib" \
            >"$work/$app/compile.log" 2>&1; then
        : > "$work/$app/compile.failed"
    fi'
t_phase=$(now_ms)
printf '%s\n' "${apps[@]}" |
    taskset -c "$cpu_list" xargs -P "$workers" -I{} \
        sh -c "$build_one" _ {} "$CKC" "$CORPUS" "$STDLIB" "$WORK"
t_compile=$(since "$t_phase")

# ---- 4. run: ONE `docker exec` for every app --------------------------------
# The plan carries only the apps that produced a binary; a compile failure is
# reconciled on the host, where its log is. `timeout` bounds each app: a batch
# has no per-app boundary, so one non-terminating program would otherwise hold
# every app behind it, and a HANG must surface as a hang rather than as a
# puzzling mismatch.
: > "$WORK/plan"
for app in "${apps[@]}"; do
    [[ -x "$WORK/$app/$app" ]] && printf '%s\n' "$app" >> "$WORK/plan"
done

cat > "$WORK/batch.sh" <<BATCH
: > verdicts
while IFS= read -r name; do
  [ -n "\$name" ] || continue
  ( cd "\$name" && exec timeout $APP_TIMEOUT "./\$name" ) </dev/null \
      >"\$name/stdout" 2>"\$name/stderr"
  printf '%s\t%s\n' "\$name" "\$?" >> verdicts
done < plan
BATCH

say "corpus-test-run: one docker exec, $(wc -l < "$WORK/plan") binaries"
t_phase=$(now_ms)
docker exec -w /work "$CONTAINER" /bin/sh /work/batch.sh ||
    { echo "corpus-test-run: the batch exec FAILED — every verdict would be missing, so this is one harness fault, not ${#apps[@]} app failures" >&2; exit 2; }

t_exec=$(since "$t_phase")

# ---- 5. reconcile, on the host ----------------------------------------------
t_phase=$(now_ms)
declare -A verdict=()
while IFS=$'\t' read -r name code; do verdict["$name"]="$code"; done < "$WORK/verdicts"

# The ```run block's string payloads, decoded: \n \t \r \\ \" and nothing else,
# left to right — the same five the Rust parser admits. Written to a file
# rather than returned, because `$(...)` eats the trailing newline that an
# exact `stdout:` contract is usually all about.
unquote_to() {
    local out_file="$1" raw="$2" out="" i=0 c n
    raw="${raw#\"}"; raw="${raw%\"}"
    while [[ $i -lt ${#raw} ]]; do
        c="${raw:$i:1}"
        if [[ "$c" == "\\" ]]; then
            n="${raw:$((i + 1)):1}"
            case "$n" in
                n) out+=$'\n' ;;
                t) out+=$'\t' ;;
                r) out+=$'\r' ;;
                \\) out+=$'\\' ;;
                '"') out+='"' ;;
                *) return 1 ;;
            esac
            i=$((i + 2))
        else
            out+="$c"
            i=$((i + 1))
        fi
    done
    printf '%s' "$out" > "$out_file"
}

fail=0
failures=()
report() { failures+=("$1"); fail=1; }

for app in "${apps[@]}"; do
    dir="$WORK/$app"
    md="$CORPUS/$app/run.md"

    if [[ ! -f "$md" ]]; then
        report "$app: no run.md. Every app here must declare its runtime contract in a \`\`\`run block; an app that only needs to be read belongs in tests/corpus/."
        continue
    fi

    # The single ```run fence. Prose and any other fenced block are ignored, so
    # an example can be shown in the file without being read as data.
    block="$(awk '/^```run$/{f=1;next} /^```/{if(f)exit} f' "$md")"
    [[ -n "$block" ]] || { report "$app/run.md: no \`\`\`run block"; continue; }

    want_exit=""; want_stdout=""; has_stdout=0; binary_max="$DEFAULT_BINARY_MAX"
    stdout_contains=(); stderr_contains=(); malformed=""
    while IFS= read -r line; do
        line="${line#"${line%%[![:space:]]*}"}"   # strip any indent
        [[ -n "$line" ]] || continue
        key="${line%%:*}"; val="${line#*:}"; val="${val# }"
        case "$key" in
            exit)             want_exit="$val" ;;
            stdout)           want_stdout="$val"; has_stdout=1 ;;
            stdout_contains)  stdout_contains+=("$val") ;;
            stderr_contains)  stderr_contains+=("$val") ;;
            binary_max)       binary_max="$val" ;;
            *)                malformed="$line" ;;
        esac
    done <<< "$block"
    [[ -z "$malformed" ]] || { report "$app/run.md: unknown key in \`$malformed\`"; continue; }
    [[ -n "$want_exit" ]] || { report "$app/run.md: no \`exit:\` line — it is mandatory"; continue; }

    # A failed compile is NOT automatically a gate failure. `ckc run` renders
    # the diagnostic and exits 1, so that is the observation: exit 1, empty
    # stdout, the diagnostic on stderr — and `exit: nonzero` ("this must not
    # succeed") says nothing about WHERE it fails. `config_di_ambiguous` is an
    # unresolvable provider tie: failing at compile time and producing no
    # binary IS its contract. Only a declaration naming a specific code implies
    # the program got far enough to return one, and so implies a binary.
    compiled=1
    if [[ -e "$dir/compile.failed" ]]; then
        compiled=0
        got=1
        : > "$dir/stdout"
        cp "$dir/compile.log" "$dir/stderr"
    else
        got="${verdict[$app]:-}"
        if [[ -z "$got" ]]; then
            report "$app: the batch never ran it (no verdict) — the binary was built but produced no row"
            continue
        fi
        if [[ "$got" == "124" ]]; then
            report "$app: HANG — killed after ${APP_TIMEOUT}s. This is not an exit code: do NOT write \`exit: 124\`."
            continue
        fi
    fi

    problems=()

    if [[ "$want_exit" == "nonzero" ]]; then
        [[ "$got" != "0" ]] || problems+=("  exit: declared nonzero, observed 0")
    elif [[ "$got" != "$want_exit" ]]; then
        problems+=("  exit: declared $want_exit, observed $got
    to accept the new behaviour, write \`exit: $got\` in $app/run.md")
    fi

    if [[ "$has_stdout" == "1" ]]; then
        if unquote_to "$dir/want_stdout" "$want_stdout"; then
            cmp -s "$dir/want_stdout" "$dir/stdout" ||
                problems+=("  stdout: differs from the declaration
$(diff -u "$dir/want_stdout" "$dir/stdout" | sed 's/^/    /' | tail -n +3)")
        else
            problems+=("  stdout: \`$want_stdout\` carries an escape that is not one of \\n \\t \\r \\\\ \\\"")
        fi
    fi
    for needle in "${stdout_contains[@]}"; do
        if unquote_to "$dir/needle" "$needle"; then
            grep -Fqz -f "$dir/needle" "$dir/stdout" 2>/dev/null ||
                problems+=("  stdout_contains: $needle — absent from stdout")
        else
            problems+=("  stdout_contains: \`$needle\` carries an unknown escape")
        fi
    done
    for needle in "${stderr_contains[@]}"; do
        if unquote_to "$dir/needle" "$needle"; then
            grep -Fqz -f "$dir/needle" "$dir/stderr" 2>/dev/null ||
                problems+=("  stderr_contains: $needle — absent from stderr
$(sed 's/^/    /' "$dir/stderr" | head -5)")
        else
            problems+=("  stderr_contains: \`$needle\` carries an unknown escape")
        fi
    done

    # The freestanding invariant — universal over every app that produced a
    # binary, with nothing to opt out of.
    binary="$dir/$app"
    if [[ "$compiled" == "0" ]]; then
        if [[ ${#problems[@]} -eq 0 && "$want_exit" != "nonzero" ]]; then
            problems+=("  no linked binary — the app declared exit $want_exit but produced nothing")
        fi
    else
        if readelf -d "$binary" 2>/dev/null | grep -q NEEDED; then
            problems+=("  freestanding: a static ELF must have no \`NEEDED\` entries")
        fi
        symbols="$(nm "$binary" 2>/dev/null || true)"
        undefined="$(printf '%s\n' "$symbols" | awk '$1 == "U" {print}')"
        [[ -z "$undefined" ]] ||
            problems+=("  freestanding: undefined symbols present:
    $(printf '%s\n' "$undefined" | sed 's/^/    /')")
        for forbidden in "${FORBIDDEN_SYMBOLS[@]}"; do
            case "$symbols" in
                *"$forbidden"*) problems+=("  freestanding: binary references \`$forbidden\`, so it is not freestanding") ;;
            esac
        done
        size="$(stat -c %s "$binary")"
        if [[ "$size" -gt "$binary_max" ]]; then
            problems+=("  size: $size bytes exceeds the ${binary_max}-byte ceiling
        if the growth is intended and justified, raise it with \`binary_max: $size\` AND say why in the run.md prose")
        fi
    fi

    if [[ ${#problems[@]} -eq 0 ]]; then
        say "$(printf 'ok   %-44s -> %s' "$app" "$got")"
    else
        report "$app:
$(printf '%s\n' "${problems[@]}")"
    fi
done

t_reconcile=$(since "$t_phase")

# ---- 6. one report ----------------------------------------------------------
# Every app is reconciled before anything is printed, so one run tells you
# everything that is broken rather than the first thing.
# Verbose gets the phases: the total alone cannot tell a slow compiler from a
# slow batch, and the whole point of this shape is that the exec is ONE line
# item rather than ${#apps[@]} of them. Quiet gets the total, which is the one
# number a gate always owes its caller.
total="$(since "$t_run_start")"
say "$(printf 'timing: build %s · container %s · compile %s (%s apps, %s-way) · exec %s · reconcile %s' \
    "$t_build" "$t_container" "$t_compile" "${#apps[@]}" "$workers" "$t_exec" "$t_reconcile")"

if [[ "$fail" -eq 0 ]]; then
    echo "ALL GREEN (${#apps[@]} apps) — $total"
    exit 0
fi

echo >&2
echo "FAILED — ${#failures[@]} of ${#apps[@]} apps — $total:" >&2
echo >&2
printf '%s\n\n' "${failures[@]}" >&2
exit 1
