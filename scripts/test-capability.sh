#!/usr/bin/env bash
# THE capability-matrix gate — every cell in `tests/capability/` reconciled
# against what the compiler actually does with it, strictly, in both directions.
#
# SHAPE
#   One compiler build. No container. N cells across the rotating CPU mask.
#
#     1. `cargo build -p ckc --profile bootstrap`   — once, optimized
#     2. the three ledgers                          — counted, not trusted
#     3. per cell, in parallel: materialize its `# page:` blocks as a project,
#        then `ckc outcome` — the compiler states, in one line, how far it got
#     4. reconcile the printed line against the declared `# capability` block
#
# NO DOCKER, deliberately (owner directive). The cells that assemble used to
# link into the shared `ck-test` container and run there — one round trip
# per cell to read one exit code per cell. The emitted binary is `-nostdlib -static -no-pie` with an
# empty `NEEDED`, so it is the same binary either way (`link.rs`: "the same
# binary runs host-side"), and the floor opens `meta.stream` at `AT_FDCWD`, so a
# `tests:` tally reads back from the run's own scratch dir exactly as it read
# back through the mount. `tests/corpus_test_run/` keeps the container, so the
# Alpine/musl path stays proven by 106 apps rather than re-proven by 475 cells.
#
# STRICT IN BOTH DIRECTIONS. A cell that starts WORKING fails exactly as loudly
# as one that breaks: the declaration is updated in the same commit as the
# change that moved it. The matrix is a ratchet, not a snapshot.
#
# VARIANTS, NEVER PROSE. The outcome is `ckc outcome`'s line, which the compiler
# renders from the error VARIANT (`ck_lower::LowerError::kind`, the
# `ck_codegen::CodegenError` shape, the `E####` codes). Rewording a diagnostic
# cannot move a cell — and this gate never greps a rendered message, which is
# the discipline that keeps that true.
#
# Usage: scripts/test-capability.sh [-v|--verbose] [--keep] [cell ...]
#   -v          every cell's verdict and the per-phase timing. Default is quiet:
#               failures, the ledgers, and the total.
#   --keep      leave the materialized projects for inspection
#   cell ...    reconcile only these cells (by name, no extension)

set -euo pipefail

SELF="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd -- "$SELF/.." && pwd)"
CELLS="$REPO_ROOT/tests/capability"
STDLIB="$REPO_ROOT/tests/corpus/stdlib"
CKC="$REPO_ROOT/src/rust/target/bootstrap/ckc"
# The ledgers' ONE home while the Rust twin still exists. Read, never copied:
# two gates carrying their own spelling of a ratchet is how a ratchet stops
# ratcheting. When `capability.rs` is deleted, this read fails loudly and the
# three numbers move into this file with their provenance.
LEDGER_SRC="$REPO_ROOT/src/rust/crates/ck_driver/tests/capability/ledger.rs"

# ---- materialize + observe one cell (internal worker mode) ------------------
# The script re-invokes ITSELF per cell rather than inlining a `sh -c` string:
# the materializer is a real function with the fixture format's rules in it, and
# a format rule written twice is a format rule that will differ once.
materialize() { # $1 = fixture, $2 = app dir
    local src="$1" out="$2" cur="" line target stem
    rm -rf "$out"
    mkdir -p "$out"
    while IFS= read -r line || [[ -n "$line" ]]; do
        case "$line" in
            '# page: '*)
                target="${line#\# page: }"
                target="$out/${target#/}"
                mkdir -p "$(dirname "$target")"
                : > "$target"
                cur="$target"
                continue
                ;;
            '# capability'* | '# expected:'* | '# trap'* | '# tests'*)
                cur=""
                continue
                ;;
        esac
        [[ -n "$cur" ]] && printf '%s\n' "$line" >> "$cur"
    done < "$src"
    # The cells are about language shapes, not project boilerplate, so the
    # manifest is synthesized when the fixture does not supply one.
    if [[ ! -f "$out/project.ck" ]]; then
        stem="$(basename "${src%.cktest}")"
        printf 'mod Project\n\nconst name: String = "%s";\nconst deps: List<String> = [];\n' \
            "$stem" > "$out/project.ck"
    fi
}

if [[ "${1:-}" == "--observe-chunk" ]]; then
    # One `ckc` process for a whole chunk. The stdlib artifact is memoized per
    # PROCESS (`matcher_eval::build_matcher_and_claims`), so this is the whole
    # difference between 12 stdlib builds and one per cell: the batch pays it
    # once and every later cell in the chunk reads the memo.
    chunk="$2"
    chunk_entry="$3"
    apps="$4"
    dirs=()
    while IFS= read -r cell; do
        [[ -n "$cell" ]] || continue
        materialize "$CELLS/$cell.cktest" "$apps/$cell"
        dirs+=("$apps/$cell")
    done < "$chunk"
    [[ ${#dirs[@]} -gt 0 ]] || exit 0
    flags=()
    [[ "$chunk_entry" == "test" ]] && flags=(--entry test)
    # A per-app failure is a ROW, not an abort, so a non-zero exit here means
    # only "some app could not be answered" — never "the chunk was abandoned".
    "$CKC" outcome --stdlib "$STDLIB" "${flags[@]}" "${dirs[@]}" \
        > "$chunk.rows" 2> "$chunk.err" || true
    exit 0
fi

# ---- flags ------------------------------------------------------------------
keep=0
verbose=0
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
        -*) echo "test-capability: unknown flag \`$1\`; try -h" >&2; exit 64 ;;
        *) break ;;
    esac
done

now_ms() { date +%s%3N; }
since() { printf '%d.%03ds' "$(( ($(now_ms) - $1) / 1000 ))" "$(( ($(now_ms) - $1) % 1000 ))"; }
t_run_start=$(now_ms)

# ---- the machine: one mask, shared with every other gate --------------------
# shellcheck source=lib/rotate-cpus.sh
source "$REPO_ROOT/scripts/lib/rotate-cpus.sh"
refuse_if_bad_cpus_online "test-capability"
compute_rotating_mask
workers=12
online=$(echo "$cpu_list" | tr ',' '\n' | grep -c .)
[[ "$online" -lt "$workers" ]] && workers="$online"
say "capability: rotation #${rotation_idx} — excluding physical core ${excluded_core}" \
    "(logical:${excluded_cpus}) — ${workers} workers on: ${cpu_list}"

# ---- 1. the compiler: ONE build ---------------------------------------------
say "capability: cargo build -p ckc --profile bootstrap"
t_phase=$(now_ms)
taskset -c "$cpu_list" cargo build --manifest-path "$REPO_ROOT/src/rust/Cargo.toml" \
    -p ckc --profile bootstrap --quiet
t_build=$(since "$t_phase")
[[ -x "$CKC" ]] || { echo "capability: no ckc at $CKC" >&2; exit 2; }

# ---- the cell set: structural, never a list ---------------------------------
cells=()
if [[ $# -gt 0 ]]; then
    for c in "$@"; do
        c="$(basename "${c%.cktest}")"
        [[ -f "$CELLS/$c.cktest" ]] || { echo "capability: no cell \`$c\`" >&2; exit 2; }
        cells+=("$c")
    done
    subset=1
else
    while IFS= read -r f; do cells+=("$(basename "${f%.cktest}")"); done \
        < <(find "$CELLS" -maxdepth 1 -name '*.cktest' | sort)
    subset=0
fi
[[ ${#cells[@]} -gt 0 ]] ||
    { echo "REFUSED: tests/capability/ holds no cells — the gate would pass vacuously" >&2; exit 2; }

fail=0
failures=()
report() { failures+=("$1"); fail=1; }

# ---- 2. the ledgers: counted, then compared ---------------------------------
# `// STATUS:` matched at the start of a line, so a STATUS quoted inside a
# cell's prose cannot be mistaken for the cell's own marker.
# The visibility prefix is optional in the pattern: the constants are
# `pub(crate)` since the ledger split (the assertions live in `main.rs`), and a
# reader that only matched a bare `const` would go silent on a move it should
# have refused. It refuses on no-match either way — see below.
ledger() {
    local name="$1" value
    value="$(sed -n "s/^\(pub(crate) \)\?const $name: usize = \([0-9]\+\);.*/\2/p" "$LEDGER_SRC")"
    [[ -n "$value" ]] || {
        echo "capability: REFUSING — cannot read \`$name\` from $LEDGER_SRC. The ledger is the gate; a gate that cannot read its own ratchet is not a gate." >&2
        exit 2
    }
    printf '%s' "$value"
}
ratchet() { # $1 = what, $2 = observed, $3 = declared, $4 = up-instruction, $5 = down-instruction
    [[ "$2" == "$3" ]] && return 0
    if [[ "$2" -gt "$3" ]]; then
        report "ledger $1: $2 observed, \`$1\` says $3 — $4"
    else
        report "ledger $1: $2 observed, \`$1\` says $3 — $5"
    fi
}

if [[ "$subset" == "0" ]]; then
    # ONE awk pass for every cell rather than a `sed` per cell. `nextfile`
    # after the first hit keeps the Rust rule exactly: a cell's marker is its
    # FIRST `// STATUS:` line, matched at line start, so a STATUS quoted inside
    # a cell's prose cannot be mistaken for the cell's own.
    broken=0
    marked=0
    while IFS= read -r status; do
        marked=$((marked + 1))
        [[ "$status" == BROKEN* ]] && broken=$((broken + 1))
    done < <(awk 'FNR==1{done=0}
                  !done && /^\/\/ STATUS:/{ sub(/^\/\/ STATUS:[[:space:]]*/, ""); print; done=1; nextfile }' \
                  "$CELLS"/*.cktest)
    unmarked=$(( ${#cells[@]} - marked ))
    ratchet CELL_COUNT "${#cells[@]}" "$(ledger CELL_COUNT)" \
        "cells were ADDED. Raise it in this commit: the matrix ratchets UP, and a slice that moves a capability lands its cells alongside the change that moved it." \
        "cells were REMOVED. A cell is only removed when the law it pins stops existing; if that is what happened, lower it in this commit and name the retired law."
    ratchet BROKEN_CELL_COUNT "$broken" "$(ledger BROKEN_CELL_COUNT)" \
        "a bug was newly pinned. That is good work, but it is a deliberate act: raise it in this commit and say which bug you recorded." \
        "a FIX LANDED. Lower it in the same commit as the fix — an untightened ratchet is debt."
    ratchet UNMARKED_CELL_COUNT "$unmarked" "$(ledger UNMARKED_CELL_COUNT)" \
        "a cell was added without a \`// STATUS:\` marker. Mark it rather than raising this: the target is 0." \
        "markers were added. Lower it in this commit."
    say "capability: ledgers — ${#cells[@]} cells, $broken BROKEN, $unmarked unmarked"
else
    say "capability: subset run (${#cells[@]} cells) — the ledgers are not asserted"
fi

# ---- 3. observe: every cell, across the pool --------------------------------
WORK="$(mktemp -d "${TMPDIR:-/tmp}/ck-capability.XXXXXX")"
# shellcheck disable=SC2329  # invoked by `trap cleanup EXIT` below.
cleanup() {
    local rc=$?
    if [[ "$keep" == "1" ]]; then
        echo "capability: --keep — work dir $WORK" >&2
    else
        rm -rf "$WORK"
    fi
    exit "$rc"
}
trap cleanup EXIT

# The declared blocks for every cell in ONE awk pass — one `awk` per cell became one.
# The array is keyed by cell, so the reconcile loop below forks nothing at all.
declare -A DECL=()
while IFS=$'\t' read -r cell line; do
    DECL["$cell"]+="$line"$'\n'
done < <(awk -v FS='\n' '
    FNR==1 { f=0; name=FILENAME; sub(/.*\//, "", name); sub(/\.cktest$/, "", name) }
    /^# capability/ { f=1; next }
    f && /^# [a-z]/ { f=0 }
    f && NF { print name "\t" $0 }' "$CELLS"/*.cktest)

# Two batches, not one invocation per cell: the entry is a per-INVOCATION flag, so the
# cells are partitioned by it and each partition is chunked across the pool. A
# `tests:` outcome implies the test entry — it is observable nowhere else, and
# the fixture is forbidden from also writing the line ("one spelling per fact").
run_cells=()
test_cells=()
for cell in "${cells[@]}"; do
    if [[ "${DECL[$cell]:-}" =~ (^|$'\n')[[:space:]]*(entry:[[:space:]]*test|tests:) ]]; then
        test_cells+=("$cell")
    else
        run_cells+=("$cell")
    fi
done

say "capability: observing ${#cells[@]} cells (${workers}-way, ${#test_cells[@]} on the test entry, no container)"
t_phase=$(now_ms)
mkdir -p "$WORK/chunks" "$WORK/apps"
chunks=()
plan_chunks() { # $1 = entry, $2.. = cells
    local entry_kind="$1" n i=0 per
    shift
    [[ $# -gt 0 ]] || return 0
    per=$(( ($# + workers - 1) / workers ))
    for cell in "$@"; do
        n=$(( i / per ))
        printf '%s\n' "$cell" >> "$WORK/chunks/$entry_kind.$n"
        i=$((i + 1))
    done
    for f in "$WORK/chunks/$entry_kind".*; do chunks+=("$f"); done
}
plan_chunks run "${run_cells[@]}"
plan_chunks test "${test_cells[@]}"

# shellcheck disable=SC2016  # deliberate: `$1`/`$2` are the CHILD `sh`'s
# positional parameters, bound by the `_ "$0" "$WORK"` tail.
printf '%s\n' "${chunks[@]}" |
    taskset -c "$cpu_list" xargs -P "$workers" -I{} \
        sh -c 'entry=${1##*/}; exec "$0" --observe-chunk "$1" "${entry%%.*}" "$2"' \
            "$0" {} "$WORK/apps"
t_observe=$(since "$t_phase")

# Every chunk's rows, keyed by cell. A cell whose row is missing is reported as
# a missing OBSERVATION below, never skipped: a compiler that died mid-chunk
# would otherwise take its remaining cells out of the gate silently.
declare -A OBSERVED=()
while IFS= read -r row; do
    cell="${row%%$'\t'*}"
    OBSERVED["$cell"]="${row#*$'\t'}"
done < <(cat "$WORK/chunks"/*.rows 2>/dev/null || true)

# ---- 4. reconcile -----------------------------------------------------------
# The declared block, in the compiler's own canonical spelling: `typecheck:`
# codes are a MULTISET (sorted, so emission order cannot move a cell), and the
# `entry:` line is written only where it carries information — never beside a
# `tests:` outcome, which already implies the test entry.
t_phase=$(now_ms)
canon() { # stdin: a raw `# capability` body -> canonical form on stdout
    local entry_kind=run outcome="" seen=0 line codes
    while IFS= read -r line; do
        line="${line#"${line%%[![:space:]]*}"}"
        line="${line%"${line##*[![:space:]]}"}"
        [[ -n "$line" ]] || continue
        if [[ "$line" == entry:* ]]; then
            entry_kind="${line#entry:}"
            entry_kind="${entry_kind//[[:space:]]/}"
            [[ "$entry_kind" == test ]] || { echo "BAD: \`entry: $entry_kind\` — only \`test\` is admitted (\`run\` is the unwritable default)"; return 0; }
        else
            seen=$((seen + 1))
            outcome="$line"
        fi
    done
    [[ "$seen" -eq 1 ]] || { echo "BAD: a \`# capability\` block holds exactly one outcome line, found $seen"; return 0; }
    # The sort pipeline is six processes; only a MULTI-code line owes one, and
    # 450 of the 475 cells declare a single code or none.
    if [[ "$outcome" == typecheck:*,* ]]; then
        # `sed` per line, never `tr -d '[:space:]'`: tr would delete the
        # newlines this pipeline sorts ON, folding four codes into one lexeme.
        codes="$(printf '%s' "${outcome#typecheck:}" | tr ',' '\n' | sed 's/[[:space:]]//g' \
            | grep -v '^$' | sort | paste -sd',' - | sed 's/,/, /g')"
        outcome="typecheck: $codes"
    fi
    [[ "$entry_kind" == test && "$outcome" != tests:* ]] && printf 'entry: test\n'
    printf '%s\n' "$outcome"
}

stage_rank() {
    case "$1" in
        typecheck:*)    printf 1 ;;
        lower:*)        printf 2 ;;
        monomorphize:*) printf 3 ;;
        codegen:*)      printf 4 ;;
        init:*)         printf 5 ;;
        runs:*)         printf 6 ;;
        tests:*)        printf 7 ;;
        *)              printf 0 ;;
    esac
}

for cell in "${cells[@]}"; do
    raw="${DECL[$cell]:-}"
    if [[ -z "${raw//[[:space:]]/}" ]]; then
        report "$cell: no \`# capability\` block — every cell must declare its outcome"
        continue
    fi
    declared="$(printf '%s' "$raw" | canon)"
    if [[ "$declared" == BAD:* ]]; then
        report "$cell: ${declared#BAD: }"
        continue
    fi

    row="${OBSERVED[$cell]:-}"
    if [[ -z "$row" ]]; then
        report "$cell: NO OBSERVATION — \`ckc outcome\` produced no row for it. Its batch died before reaching it; that is a harness fault, not a cell result."
        continue
    fi
    if [[ "$row" == ERROR* ]]; then
        report "$cell: the compiler could not state an outcome:
    ${row#ERROR$'\t'}"
        continue
    fi
    observed="${row//$'\t'/$'\n'}"

    if [[ "$declared" == "$observed" ]]; then
        say "$(printf 'ok   %-58s %s' "$cell" "${row//$'\t'/ | }")"
        continue
    fi

    d_last="${declared##*$'\n'}"
    o_last="${observed##*$'\n'}"
    if [[ "$(stage_rank "$o_last")" -gt "$(stage_rank "$d_last")" ]]; then
        direction="the cell moved FORWARD — it now gets further through the pipeline"
    elif [[ "$(stage_rank "$o_last")" -lt "$(stage_rank "$d_last")" ]]; then
        direction="the cell REGRESSED — it now stops earlier in the pipeline"
    else
        direction="the cell stops at the same stage, with a different result"
    fi
    report "$cell: capability mismatch — $direction.
  declared:
    ${declared//$'\n'/$'\n'    }
  actual:
    ${observed//$'\n'/$'\n'    }
  Write the \`# capability\` block as exactly:

    ${observed//$'\n'/$'\n'    }

  in the same commit as the change that moved it (ratchets only ratchet)."
done
t_reconcile=$(since "$t_phase")

# ---- 5. one report ----------------------------------------------------------
total="$(since "$t_run_start")"
say "$(printf 'timing: build %s · observe %s (%s cells, %s-way) · reconcile %s' \
    "$t_build" "$t_observe" "${#cells[@]}" "$workers" "$t_reconcile")"

if [[ "$fail" -eq 0 ]]; then
    echo "ALL GREEN (${#cells[@]} cells, no container) — $total"
    exit 0
fi

echo >&2
echo "FAILED — ${#failures[@]} of ${#cells[@]} cells — $total:" >&2
echo >&2
printf '%s\n\n' "${failures[@]}" >&2
exit 1
