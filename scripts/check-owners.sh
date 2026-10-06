#!/usr/bin/env bash
# One concept, one owner, one path. scripts/test-rewrite.sh runs it beside
# scripts/check-layers.sh; it only reads files, so it also runs alone.
#
#   scripts/check-owners.sh
#
# The old Rust compiler implemented "a list" several times over: three layout
# sources, three index paths, `len` in three places. Each concept below has
# exactly one place allowed to implement it, and a textual signal that finds an
# implementation anywhere else:
#
#   concept                                     owner
#   size, alignment, offset, stride, length     layout/
#     width arithmetic
#   reading CkLang source text: tokens,         lexer/, and the parser in the
#     characters, number tokens                 top level of parser/
#   the CkType subclasses                       checker/
#   a bounded value, one that carries a         checker/ListType.cs, alone
#     capacity
#   each concept registered with `own` below    the owner named there
#
# Comments are stripped before matching, so a doc comment may name anything.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
compiler="${1:-$(cd "$here/.." && pwd)/src/CkLang.Compiler}"

# The second reader of CkLang: the stdlib skim reader steps over the stdlib with
# its own cursor loop beside the real parser. The next slice deletes it. This
# list must only shrink: a new file that drives tokens outside the parser fails,
# and an entry whose file is gone or no longer reads tokens must be removed.
SECOND_READER=(
    parser/Stdlib/Skimmer.cs
    parser/Stdlib/StdlibReader.cs
    parser/Stdlib/DeclarationReader.cs
    parser/Stdlib/ImplReader.cs
    parser/Stdlib/OperatorReader.cs
)

# Every layout record the layout layer builds. Built anywhere else, it is a
# second source of sizes and offsets.
LAYOUT_TYPES='TypeLayout|BoundedLayout|RecordLayout|FieldLayout|RegionLayout|ImageLayout|PlacedRegion|PlacedSlot'
LAYOUT_SIGNALS=(
    '\bLayoutRules\b'
    '\bAlignUp\b'
    "\bnew\s+($LAYOUT_TYPES)\b"
    "\b($LAYOUT_TYPES)\??\s+\w+\s*(\([^)]*\))?\s*(=|=>)\s*new\s*\("
)

# Tokenizing, character scanning and number reading of source text.
SOURCE_SIGNALS=(
    '\bCoreLexer\b'
    '\bTokenCursor\b'
    '\bchar\.(Is|To)\w*\s*\('
    '\.Text\s*\['
    '\bSyntax\.(Quote|Escape|NewLine|Underscore|LineComment)\b'
    'using\s+static\s+CkLang\.Compiler\.Lexer\.Syntax\b'
    '\b(sbyte|byte|short|ushort|int|uint|long|ulong|nint|nuint|Int16|Int32|Int64|Int128|UInt16|UInt32|UInt64|UInt128|decimal|double|float|BigInteger)\.(Try)?Parse\s*\('
)

# Driving the token stream is what a reader of CkLang does.
TOKEN_SIGNAL='\b(CoreLexer|TokenCursor)\b'

# A CkType subclass, its header possibly spread over several lines.
CKTYPE_SUBCLASS='\b(?:record|class)\s+(\w+)[^{;]*?:\s*CkType\b'

# A member that carries a capacity.
CAPACITY_MEMBER='\b(int|uint|long|ulong|nint|Int128)\??\s+(Capacity|Bound|Size|Length|MaxLength|Measure)\b'

BOUNDED_OWNER=checker/ListType.cs

# `own <signal> <owners> <concept>`: the Perl regex <signal> may match only in a
# file whose path under src/CkLang.Compiler starts with one of <owners>, a
# space-separated list of path prefixes.
OWNED_SIGNALS=()
OWNED_OWNERS=()
OWNED_CONCEPTS=()
own() {
    OWNED_SIGNALS+=("$1")
    OWNED_OWNERS+=("$2")
    OWNED_CONCEPTS+=("$3")
}

# Lowering once rebuilt the checker's scopes by name, a second name resolution.
own '\bScopes\b' 'checker/' "resolving a name, which the checker records as the name's \`let\`"

# Lowering once parsed integer tokens and decoded string escapes again. The
# checker reads each literal once and records its value.
own '\b(IntegerLiterals|StringLiterals)\b' 'lexer/ checker/' "reading a literal's value, which the checker records"

# An integer range copied from C# drifts from the stdlib's Int.
own '\b(long|Int64|ulong|UInt64)\s*\.\s*(MinValue|MaxValue)\b' 'checker/IntegerType.cs' \
    "an integer type's range, which the stdlib declares and IntegerType answers"

# A Floor leaf's name, fold and IR hang off its one entry in checker/FloorLeaves.cs.
own '\bnew\s+FloorLeaf\b|\bFloorLeaf\??\s+\w+\s*(\([^)]*\))?\s*(=|=>)\s*new\s*\(' 'checker/FloorLeaves.cs' \
    "declaring a Floor leaf the compiler folds or lowers"

# A list's length place, width and capacity were built separately by every
# reader and writer of a length.
own '\b(LengthOffset|LengthWidth)\b' 'layout/ lowering/ListLength.cs' \
    "a list's live length, which lowering takes from ListLength alone"

# "Is this one scalar" was spelled out at each place that asked it.
own '\b(IntegerType|BoolType)\s+or\s+\(?\s*(IntegerType|BoolType)\b' 'checker/CkType.cs' \
    "whether a type is one scalar, which CkType.IsScalar answers"

failures=0
fail() {
    echo "FAIL  owners: $*" >&2
    failures=$((failures + 1))
}

sources() {
    find "$compiler" -name '*.cs' -not -path '*/bin/*' -not -path '*/obj/*' | sort
}

# Prints `line: text` for every line of $1 that matches the Perl regex $2 once
# its `//` comment is stripped.
hits() {
    perl -ne 'BEGIN { $re = shift @ARGV } s{//.*$}{}; print "$.: $_" if /$re/' "$2" "$1"
}

# Whether the file, with comments stripped, matches the Perl regex $2 at all.
matches() {
    [[ -n "$(hits "$1" "$2")" ]]
}

# Prints the name of every CkType subclass declared in $1.
cktype_subclasses() {
    perl -0777 -ne 'BEGIN { $re = shift @ARGV } s{//[^\n]*}{}g; print "$1\n" while /$re/g' "$CKTYPE_SUBCLASS" "$1"
}

# Whether the path $1 starts with one of the space-separated prefixes in $2.
owned_by() {
    local prefix
    for prefix in $2; do
        [[ "$1" == "$prefix"* ]] && return 0
    done
    return 1
}

in_second_reader() {
    [[ " ${SECOND_READER[*]} " == *" $1 "* ]]
}

for entry in "${SECOND_READER[@]}"; do
    if [[ ! -f "$compiler/$entry" ]]; then
        fail "$entry is gone; remove it from SECOND_READER"
    elif ! matches "$compiler/$entry" "$TOKEN_SIGNAL"; then
        fail "$entry no longer reads tokens; remove it from SECOND_READER"
    fi
done

bounded=()
while IFS= read -r file; do
    rel="${file#"$compiler"/}"
    layer="${rel%%/*}"

    if [[ "$layer" != layout ]]; then
        for signal in "${LAYOUT_SIGNALS[@]}"; do
            while IFS= read -r hit; do
                fail "$rel:${hit%%:*}: layout arithmetic belongs to layout/ alone:${hit#*:}"
            done < <(hits "$file" "$signal")
        done
    fi

    if [[ "$layer" != lexer && "$layer" != parser ]]; then
        for signal in "${SOURCE_SIGNALS[@]}"; do
            while IFS= read -r hit; do
                fail "$rel:${hit%%:*}: reading source text belongs to lexer/ and parser/ alone:${hit#*:}"
            done < <(hits "$file" "$signal")
        done
    elif [[ "$layer" == parser && "$rel" == parser/*/* ]] && ! in_second_reader "$rel"; then
        while IFS= read -r hit; do
            fail "$rel:${hit%%:*}: a second reader of CkLang; only the parser in parser/ reads tokens:${hit#*:}"
        done < <(hits "$file" "$TOKEN_SIGNAL")
    fi

    for i in "${!OWNED_SIGNALS[@]}"; do
        owned_by "$rel" "${OWNED_OWNERS[$i]}" && continue
        while IFS= read -r hit; do
            fail "$rel:${hit%%:*}: ${OWNED_CONCEPTS[$i]} belongs to ${OWNED_OWNERS[$i]} alone:${hit#*:}"
        done < <(hits "$file" "${OWNED_SIGNALS[$i]}")
    done

    while IFS= read -r name; do
        [[ "$layer" == checker ]] || fail "$rel: the type \`$name\` derives from CkType outside checker/"
        if matches "$file" "$CAPACITY_MEMBER"; then
            bounded+=("$rel")
        fi
    done < <(cktype_subclasses "$file")
done < <(sources)

if [[ "${bounded[*]-}" != "$BOUNDED_OWNER" ]]; then
    fail "exactly one bounded type, $BOUNDED_OWNER, may carry a capacity; found: ${bounded[*]-none}"
fi

if [[ "$failures" -gt 0 ]]; then
    echo "check-owners: $failures failure(s)" >&2
    exit 1
fi
echo "check-owners: every concept has one owner"
