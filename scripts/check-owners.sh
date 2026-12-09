#!/usr/bin/env bash
# One concept, one owner, one path. scripts/test.sh runs it beside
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
#     width arithmetic, a function's frame
#   reading CkLang source text: tokens,         lexer/, and the parser in the
#     characters, number tokens                 top level of parser/
#   the CkType subclasses                       hir/types/
#   a bounded value, one that carries a         hir/types/ListType.cs, alone
#     capacity
#   each concept registered with `own` below    the owner named there
#
# Comments are stripped before matching, so a doc comment may name anything.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
compiler="${1:-$(cd "$here/.." && pwd)/src/CkLang.Compiler}"

# Every layout record the layout layer builds, a function's frame among them,
# which it lays out over the LIR's slots. Built anywhere else, it is a second
# source of sizes and offsets.
LAYOUT_TYPES='TypeLayout|BoundedLayout|RecordLayout|FieldLayout|DataLayout|ScalarLayout|IrFrame'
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

# Driving the token stream is what a reader of CkLang does. The one reader is
# the lexer and the parser in the top level of parser/: a stdlib unit and a
# program go through the same SourceParser, so a second reader has no excuse.
TOKEN_SIGNAL='\b(CoreLexer|TokenCursor)\b'

# A CkType subclass, its header possibly spread over several lines.
CKTYPE_SUBCLASS='\b(?:record|class)\s+(\w+)[^{;]*?:\s*CkType\b'

# A member that carries a capacity: a number, or the CkType of one a value parameter stands for.
CAPACITY_MEMBER='\b(int|uint|long|ulong|nint|Int128|CkType)\??\s+(Capacity|Bound|Size|Length|MaxLength|Measure)\b'

BOUNDED_OWNER=hir/types/ListType.cs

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
# checker reads each literal once and records its value. OperatorTable reads
# one more, an operator's precedence, because a program parses by it before
# any checker runs.
own '\b(IntegerLiterals|FractionLiterals|StringLiterals|CharLiterals|Escapes)\b' 'lexer/ checker/ parser/OperatorTable.cs' \
    "reading a literal's value, which the checker records"

# An integer range copied from C# drifts from the stdlib's Int.
own '\b(long|Int64|ulong|UInt64)\s*\.\s*(MinValue|MaxValue)\b' 'hir/types/IntegerType.cs' \
    "an integer type's range, which the stdlib declares and IntegerType answers"

# The names of the types the language needs were spelled at each place that found one. LanguageNames spells them, and
# LanguageItems alone asks the stdlib for the types they name. A name inside a longer string, as the prose of a
# diagnostic, is wording and not a lookup: the signal matches a string that is only the name.
own '"(Int|Bool|Char|Unit)"' 'hir/types/LanguageNames.cs' \
    "spelling the name of a type the language needs, which LanguageNames alone does"
own '\bRequired\s*\(\s*LanguageNames\.' 'checker/LanguageItems.cs' \
    "finding the stdlib's Int, Bool, Char or Unit, which LanguageItems alone does"

# A Floor leaf's name, fold and IR hang off its one entry in checker/FloorLeaves.cs.
own '\bnew\s+FloorLeaf\b|\bFloorLeaf\??\s+\w+\s*(\([^)]*\))?\s*(=|=>)\s*new\s*\(' 'checker/FloorLeaves.cs' \
    "declaring a Floor leaf the compiler folds or lowers"

# A list's length place, width and capacity were built separately by every
# reader and writer of a length. Its occupancy bits are placed once.
own '\b(BitsOffset|BitBytes)\b' 'layout/' \
    "a list's occupancy bits, which the layout layer alone places"

# A `let`'s type was once kept beside it in two records and found again by a
# linear scan for the node. What a pass settles for a node lies in a slot of the
# node itself, written once.
own '\bReferenceEquals\s*\(' 'hir/nodes/Slot.cs' \
    "finding what a pass settled for a node, which a slot of the node holds"

# "Is this one scalar" was spelled out at each place that asked it. The checker
# asks it too, for the word a result stored in bytes takes, so the type answers.
own '\b(IntegerType|BoolType)\s+or\s+\(?\s*(IntegerType|BoolType)\b' 'hir/types/CkType.cs' \
    "whether a type is one scalar, which CkType.Scalar answers"

# The stdlib once had a second item grammar beside the program's, picked by a
# flag, with its own call and `if` parser. One table reads every item, and one
# expression parser builds every expression node.
own '\bFunc\s*<\s*Item\s*>' 'parser/DeclarationParser.cs' \
    "reading an item, which DeclarationParser's one table does for every file"
own '\bnew\s+FnSignature\b' 'parser/DeclarationParser.cs' \
    "reading a function's header, which DeclarationParser.ParseFn does for every function"
own '\bnew\s+\w+Expression\s*\(|\b\w+Expression\??\s+\w+\s*\([^)]*\)\s*=>\s*new\s*\(' 'parser/ExpressionParser.cs' \
    "building an expression node, which ExpressionParser alone does"

# `a::b` was once one node that the checker split into a path or a coercion by
# name resolution, and a second reader of `::` sat in TypeParser. The lexer
# decides once: `::<` is one token that opens a coercion, and `::` a path's. A
# path is a path whether it names a value, an effect or a type, so PathReader
# reads every `::` and the readers of expressions and of types ask it.
own '\b(PathSeparator|CoercionOpen)\b|\bnew\s+PathSegment\b' 'lexer/ parser/PathReader.cs' \
    "reading \`::\` as a path or a coercion, which PathReader alone does"

# The comma loop was written out at eight places. TokenCursor.Separated is the
# one reader of a comma-separated list.
own '\.Comma\s+is\s+not\s+null|\.Comma\s*!=\s*null|\bComma\s*\)\s*(is\s+not\s+null|!=\s*null)|\bwhile\s*\(.*\bComma\b' \
    'parser/TokenCursor.cs' "looping over a comma-separated list, which TokenCursor.Separated does"

# Lowering reads the types the checker wrote in a function's terms, where a type
# parameter stands for each type a call pins it to. MIR holds no type parameter,
# so tomir reads every such type, and every record or variant the checker named,
# through FunctionState, which replaces them by the instance's types. The signal
# catches a read through any alias of the program: TypeOf, StoredOf or Built not
# called on the state, a slot read of a type, a variant, a record built or an
# operator's leaf, and a function's result.
own '(?<![Ss]tate\.)\b(TypeOf|StoredOf|Built)\s*\(|\bRead\s*\(\s*[\w.!?]*\.(Type|Stored|Variant|Through|Builds|Resolved|Result)\s*\)|\.\s*(Type|Stored|Variant|Through|Builds|Resolved)\s*\.\s*Read\s*\(|\bSignature\s*\.\s*Result\b' \
    'checker/ tomir/FunctionState.cs' \
    "reading the type the checker wrote for a value, which tomir reads only through FunctionState"

# A translation class that replaced a type parameter itself could miss one, and
# `Option<T>` would reach the layout layer. Only FunctionState substitutes.
own '\bConcrete\s*\(' 'tomir/FunctionState.cs hir/checked/FunctionInstance.cs' \
    "replacing a type parameter by the instance's type, which FunctionState alone does in tomir"

# A translator once read `State.Program` around FunctionState and reached the
# checker's results directly. In tomir only FunctionState holds the program.
DOOR_SIGNAL='\.Program\b'
DOOR_OWNER=tomir/FunctionState.cs

# The checker kept its own glyph-to-declaration map beside the parser's, and
# only one of them refused a glyph declared twice.
own '\b(I?ReadOnly)?Dictionary\s*<\s*string\s*,\s*\(?\s*OperatorDecl\b|\b(TryAdd|Add)\s*\(\s*\w+\.Glyph\b|\[\s*\w+\.Glyph\s*\]' \
    'parser/OperatorTable.cs' "mapping an operator glyph to its declaration, which OperatorTable alone does"

# The checker once abandoned a tree it had checked, filling what it skipped with
# ErrorType in a program that compiles. Only the pass's refusal path abandons.
own '\.Abandon\s*\(' 'checker/Checking.cs hir/nodes/' \
    "abandoning a tree, which only the check pass does for a step that refused, or a tree it does not read"

# A parser lookahead once read ahead by parsing and caught the error to back
# out, and a type resolver caught every error to answer null, so a broken stdlib
# type surfaced as a misleading message. A lookahead peeks, and an error stops
# the phase: only the boundary catches it, the driver or the CLI outside this tree.
own '\bcatch\b' 'driver/' "catching an exception, which only the driver or the CLI boundary does"

failures=0
fail() {
    echo "FAIL  owners: $*" >&2
    failures=$((failures + 1))
}

sources() {
    find "$compiler" -name '*.cs' -not -path '*/bin/*' -not -path '*/obj/*' | sort
}

# The signals above, one per line, for the one perl process that reads every file: OWNED as `signal<TAB>owners<TAB>concept`.
lines() {
    printf '%s\n' "$@"
}
owned_table() {
    local i
    for i in "${!OWNED_SIGNALS[@]}"; do
        printf '%s\t%s\t%s\n' "${OWNED_SIGNALS[$i]}" "${OWNED_OWNERS[$i]}" "${OWNED_CONCEPTS[$i]}"
    done
}

# Reads each file once and holds it to every signal, in this order: the layout signals outside layout/, the source
# signals outside lexer/ and parser/ or the token signal in a folder under parser/, the door in tomir/, then each owned
# signal outside its owners, and last the CkType subclasses it declares. A line matches a signal once its `//` comment
# is stripped. Prints `fail<TAB><failure>` for each hit, `line: text` after the file's path, and `bounded<TAB><path>`
# once per CkType subclass of a file that also declares a member that carries a capacity.
held() {
    perl -e '
        my @layout = split /\n/, $ENV{LAYOUT};
        my @source = split /\n/, $ENV{SOURCE};
        my @owned = map { [split /\t/] } split /\n/, $ENV{OWNED};
        my ($token, $door, $door_owner) = @ENV{qw(TOKEN DOOR DOOR_OWNER)};
        my ($subclass, $capacity) = @ENV{qw(SUBCLASS CAPACITY)};
        my $compiler = $ENV{compiler};
        for my $file (@ARGV) {
            open my $in, "<", $file or die "check-owners: cannot read $file: $!\n";
            my @text = <$in>;
            close $in;
            my @code = map { (my $line = $_) =~ s{//.*$}{}; $line } @text;
            (my $rel = $file) =~ s{^\Q$compiler\E/}{};
            (my $layer = $rel) =~ s{/.*}{}s;
            my $hits = sub {
                my ($signal, $says) = @_;
                for my $n (0 .. $#code) {
                    next unless $code[$n] =~ /$signal/;
                    (my $shown = $code[$n]) =~ s/\n$//;
                    printf "fail\t%s:%d: %s: %s\n", $rel, $n + 1, $says, $shown;
                }
            };
            if ($layer ne "layout") {
                $hits->($_, "layout arithmetic belongs to layout/ alone") for @layout;
            }
            if ($layer ne "lexer" && $layer ne "parser") {
                $hits->($_, "reading source text belongs to lexer/ and parser/ alone") for @source;
            } elsif ($layer eq "parser" && $rel =~ m{^parser/.*/}) {
                $hits->($token, "a second reader of CkLang; only the parser in parser/ reads tokens");
            }
            if ($layer eq "tomir" && $rel ne $door_owner) {
                $hits->($door, "reading the checked program, which tomir does only through $door_owner");
            }
            for my $rule (@owned) {
                my ($signal, $owners, $concept) = @$rule;
                next if grep { index($rel, $_) == 0 } split " ", $owners;
                $hits->($signal, "$concept belongs to $owners alone");
            }
            (my $whole = join "", @text) =~ s{//[^\n]*}{}g;
            my $bounded = grep { /$capacity/ } @code;
            while ($whole =~ /$subclass/g) {
                print "fail\t$rel: the type `$1` derives from CkType outside hir/types/\n" unless index($rel, "hir/types/") == 0;
                print "bounded\t$rel\n" if $bounded;
            }
        }
    ' "$@"
}

mapfile -t files < <(sources)
bounded=()
while IFS=$'\t' read -r kind said; do
    if [[ "$kind" == bounded ]]; then
        bounded+=("$said")
        continue
    fi
    fail "$said"
done < <(
    LAYOUT="$(lines "${LAYOUT_SIGNALS[@]}")" SOURCE="$(lines "${SOURCE_SIGNALS[@]}")" OWNED="$(owned_table)" \
        TOKEN="$TOKEN_SIGNAL" DOOR="$DOOR_SIGNAL" DOOR_OWNER="$DOOR_OWNER" SUBCLASS="$CKTYPE_SUBCLASS" \
        CAPACITY="$CAPACITY_MEMBER" compiler="$compiler" held "${files[@]}"
)

if [[ "${bounded[*]-}" != "$BOUNDED_OWNER" ]]; then
    fail "exactly one bounded type, $BOUNDED_OWNER, may carry a capacity; found: ${bounded[*]-none}"
fi

if [[ "$failures" -gt 0 ]]; then
    echo "check-owners: $failures failure(s)" >&2
    exit 1
fi
echo "check-owners: every concept has one owner"
