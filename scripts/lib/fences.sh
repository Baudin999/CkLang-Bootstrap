# shellcheck shell=bash
# The fenced blocks of the book's chapters, as book/README.md defines them. Sourced by scripts/test.sh and
# scripts/book-run.sh, never run.

# fences <dir> <chapter>...
# Writes the body of the n-th fenced block of the chapters given, counted from 1, to <dir>/<n>, and prints one line per
# block: n, its place as <chapter>:<line> and its info string, separated by tabs. A fence still open at the end of its
# file prints `unclosed`, its place and an empty info string.
fences() {
    awk -v out="$1" '
        FNR == 1 && inside { print "unclosed\t" place "\t"; inside = 0 }
        !inside && /^```/ {
            inside = 1
            n++
            body = out "/" n
            place = FILENAME ":" FNR
            printf "" >body
            print n "\t" place "\t" substr($0, 4)
            next
        }
        inside && /^```$/ { inside = 0; close(body); next }
        inside { print >body }
        END { if (inside) print "unclosed\t" place "\t" }
    ' "${@:2}"
}
