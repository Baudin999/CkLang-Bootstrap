# shellcheck shell=bash
# What a program's Main.ck pins about its run, as tests/corpus/README.md and book/README.md define it. Sourced by
# scripts/test.sh and scripts/book-archive.sh, never run. A pin is derived from the language's rules, never from a run.

# pinned_return <Main.ck>
# The Int main returns, from the one line `// returns: <Int>`. With none or more than one it prints why on stderr and
# fails.
pinned_return() {
    local pins
    mapfile -t pins < <(grep -E '^// returns: -?[0-9]+$' "$1" || true)
    if [[ "${#pins[@]}" -ne 1 ]]; then
        echo "pins main's Int in ${#pins[@]} \`// returns:\` lines, not one" >&2
        return 1
    fi
    echo "${pins[0]#// returns: }"
}

# exit_status <Int>
# The exit status of a run whose main returns <Int>: exit_group keeps its low 8 bits.
exit_status() {
    echo $(($1 & 255))
}

# pinned_lines <Main.ck>
# The lines the run writes on stdout, in order, each ended by a line break: one line `// prints: <line>` each. A program
# that pins none writes nothing.
pinned_lines() {
    grep -E '^// prints:( |$)' "$1" | sed -E 's|^// prints: ?||' || true
}
