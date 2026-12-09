# shellcheck shell=bash
# What a program's Main.ck pins about its run, as tests/corpus/README.md and book/README.md define it. Sourced by
# scripts/test.sh and scripts/book-archive.sh, never run. A pin is derived from the language's rules, never from a run.

# pins <dir> <Main.ck>...
# Reads every Main.ck given in one pass. For the n-th, counted from 1, it writes the lines the run writes on stdout to
# <dir>/<n>, in order, each ended by a line break: one line `// prints: <line>` each, none for a program that pins none.
# It prints one line per Main.ck, in order: how many lines `// returns: <Int>` pin the Int main returns, and the Int
# the last of them pins, when there is one.
pins() {
    LC_ALL=C awk -v dir="$1" '
        BEGIN {
            for (n = 1; n < ARGC; n++) {
                lines = dir "/" n
                printf "" >lines
                count = 0
                pin = ""
                while ((getline line <ARGV[n]) > 0) {
                    if (line ~ /^\/\/ returns: -?[0-9]+$/) {
                        count++
                        pin = substr(line, length("// returns: ") + 1)
                    }
                    if (line ~ /^\/\/ prints:( |$)/) {
                        sub(/^\/\/ prints: ?/, "", line)
                        print line >lines
                    }
                }
                close(ARGV[n])
                close(lines)
                print count, pin
            }
        }
    ' "${@:2}"
}

# pin_problem <count> <var>
# Sets <var> to why a Main.ck whose `// returns:` lines number <count> pins no one Int, or to nothing when it pins one.
pin_problem() {
    if [[ "$1" -eq 1 ]]; then
        printf -v "$2" '%s' ""
        return
    fi
    printf -v "$2" 'pins main'"'"'s Int in %s `// returns:` lines, not one' "$1"
}

# exit_status <Int> <var>
# Sets <var> to the exit status of a run whose main returns <Int>: exit_group keeps its low 8 bits.
exit_status() {
    printf -v "$2" '%d' $(($1 & 255))
}
