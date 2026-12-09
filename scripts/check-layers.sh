#!/usr/bin/env bash
# The layer order of src/CkLang.Compiler. scripts/test.sh runs it; it only
# reads files, so it also runs alone.
#
#   scripts/check-layers.sh
#
# Dependencies point one way. A layer may name any layer before it, never one
# after it:
#
#   foundation <- lexer <- parser <- hir <- resolve <- checker <- mir <- tomir <- proofs <- ir <- layout <- tolir <- emitters <- driver
#
# The back end runs in that order: tomir builds the MIR from the HIR, closure conversion in mir spreads its closures,
# proofs removes the checks it proves from the MIR, tolir lowers the MIR to the LIR of ir/, and the emitters write the
# LIR as assembly. Each back-end stage reads only its own input, so it names fewer layers than those before it. A fact a
# later stage needs travels in the nodes of the stage before it, and a vocabulary two stages share lives in foundation,
# the table of a program's concrete types among it. Layout answers for a type of that table, and lays out a function's
# frame over the slots of ir/ once tolir has allocated their registers, so tomir places nothing in bytes and tolir asks
# layout for every offset, stride and frame:
#
#   mir       foundation
#   tomir     foundation, hir, checker, mir
#   proofs    foundation, mir
#   ir        foundation
#   layout    foundation, ir
#   tolir     foundation, mir, ir, layout
#   emitters  foundation, ir
#
# Each folder is one layer and holds only its own namespace, so the compiler
# root holds no code and no layer sees another through the parent namespace.
# A sibling namespace is still reachable without a `using`: C# resolves
# `Driver.Project` from inside CkLang.Compiler.Lexer through the shared parent.
# So a file must not name a later layer in any of these forms:
#   using CkLang.Compiler.Driver;            and `using static`, aliases
#   CkLang.Compiler.Driver.Project           fully qualified, global:: too
#   Driver.Project                           through the shared parent
# `global using` is refused outright: one line in any layer would hand every
# file a later layer.
# A file with no namespace is refused too: its types would lie in the global
# namespace, which every layer sees without naming it.
#
# A layer can still use a type of a layer it does not name through a member of
# a type it may name, as tomir reads the Lexer's Token through
# HirApply.Operator. That reach is closed transitively, not by this script: mir
# and ir name only foundation, so no MIR or LIR node holds a type of an earlier
# stage, and a stage that reads only its input meets no such member.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
compiler="${1:-$(cd "$here/.." && pwd)/src/CkLang.Compiler}"

# folder:namespace segment, in dependency order.
LAYERS=(
    foundation:Foundation
    lexer:Lexer
    parser:Parser
    hir:Hir
    resolve:Resolve
    checker:Checker
    mir:Mir
    tomir:ToMir
    proofs:Proofs
    ir:Ir
    layout:Layout
    tolir:ToLir
    emitters:Emitters
    driver:Driver
)

# folder:the earlier namespace segments it may name, for a layer that names fewer than every earlier one.
ALLOWED=(
    mir:"Foundation"
    tomir:"Foundation Hir Checker Mir"
    proofs:"Foundation Mir"
    ir:"Foundation"
    layout:"Foundation Ir"
    tolir:"Foundation Layout Mir Ir"
    emitters:"Foundation Ir"
)

# The earlier namespace segments <folder> may name: those ALLOWED lists, or every one when it lists none.
allowed() {
    local entry
    for entry in "${ALLOWED[@]}"; do
        [[ "${entry%%:*}" == "$1" ]] && { echo "${entry#*:}"; return; }
    done
    echo "*"
}

failures=0
fail() {
    echo "FAIL  layers: $*" >&2
    failures=$((failures + 1))
}

# Holds each file of one layer, read once: <own> is its namespace segment, <later> the segments of the layers after it,
# <unread> those of the earlier layers it may not name, each a space-separated list, and the files follow. Prints one
# line per failure, in each file's order: no namespace, a namespace outside the layer, then each line that names a
# later layer, layer by layer, then each line that names an unread one. A line names the layer of segment <name> when
# it holds `CkLang.Compiler.<name>` as a whole segment, or `<name>.` after no letter, digit, `_` or `.`.
held() {
    perl -e '
        my ($own, $later, $unread, @files) = @ARGV;
        my @later = split " ", $later;
        my @unread = split " ", $unread;
        for my $file (@files) {
            open my $in, "<", $file or die "check-layers: cannot read $file: $!\n";
            my @lines = <$in>;
            close $in;
            chomp @lines;
            (my $rel = $file) =~ s{^\Q$ENV{compiler}\E/}{};
            my @namespaces = map { /^\s*namespace\s+([A-Za-z0-9_.]+)/ ? $1 : () } @lines;
            print "$rel declares no namespace, so its types lie in the global namespace every layer sees\n" unless @namespaces;
            for my $ns (@namespaces) {
                next if $ns eq "CkLang.Compiler.$own" || index($ns, "CkLang.Compiler.$own.") == 0;
                print "$rel declares namespace $ns, outside its layer CkLang.Compiler.$own\n";
            }
            my @named = ([\@later, "names the later layer %s"], [\@unread, "names %s, which is not its input"]);
            for my $each (@named) {
                my ($names, $says) = @$each;
                for my $name (@$names) {
                    for my $n (0 .. $#lines) {
                        my $line = $lines[$n];
                        next unless $line =~ /CkLang\.Compiler\.\Q$name\E(?:[^A-Za-z0-9_]|$)/ || $line =~ /(?:^|[^A-Za-z0-9_.])\Q$name\E\./;
                        printf "%s:%d: %s $says\n", $rel, $n + 1, $own, $name;
                    }
                }
            }
        }
    ' "$@"
}

sources() {
    find "$1" -name '*.cs' -not -path '*/bin/*' -not -path '*/obj/*' | sort
}

while IFS= read -r file; do
    fail "${file#"$compiler"/} sits in the compiler root, which holds no code"
done < <(find "$compiler" -maxdepth 1 -name '*.cs')

while IFS= read -r hit; do
    fail "${hit#"$compiler"/}: \`global using\` hands every layer a namespace"
done < <(sources "$compiler" | xargs -r grep -nE '^[[:space:]]*global[[:space:]]+using' || true)

if grep -nE '<Using[[:space:]]' "$compiler"/*.csproj "$compiler"/../Directory.Build.props 2>/dev/null; then
    fail "a <Using> item in the project files is a global using"
fi

known=()
for i in "${!LAYERS[@]}"; do
    folder="${LAYERS[$i]%%:*}"
    own="${LAYERS[$i]#*:}"
    known+=("$folder")
    [[ -d "$compiler/$folder" ]] || { fail "no folder $folder/ for layer $own"; continue; }
    may="$(allowed "$folder")"
    unread=()
    if [[ "$may" != "*" ]]; then
        for earlier in "${LAYERS[@]:0:$i}"; do
            name="${earlier#*:}"
            [[ " $may " == *" $name "* ]] || unread+=("$name")
        done
    fi
    later=()
    for each in "${LAYERS[@]:$((i + 1))}"; do
        later+=("${each#*:}")
    done
    mapfile -t files < <(sources "$compiler/$folder")
    while IFS= read -r failure; do
        fail "$failure"
    done < <(compiler="$compiler" held "$own" "${later[*]}" "${unread[*]}" "${files[@]}")
done

while IFS= read -r file; do
    rel="${file#"$compiler"/}"
    [[ " ${known[*]} " == *" ${rel%%/*} "* ]] || fail "$rel lies in no layer folder"
done < <(sources "$compiler")

if [[ "$failures" -gt 0 ]]; then
    echo "check-layers: $failures failure(s)" >&2
    exit 1
fi
echo "check-layers: every layer names only earlier layers, and each back-end stage only its input"
