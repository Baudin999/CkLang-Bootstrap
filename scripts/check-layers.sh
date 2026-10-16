#!/usr/bin/env bash
# The layer order of src/CkLang.Compiler, which cka cannot enforce inside one
# project. scripts/test.sh runs it; it only reads files, so it also
# runs alone.
#
#   scripts/check-layers.sh
#
# Dependencies point one way. A layer may name any layer before it, never one
# after it:
#
#   foundation <- lexer <- parser <- hir <- resolve <- checker <- layout <- mir <- tomir <- ir <- tolir <- emitters <- driver
#
# The back end runs in that order: tomir builds the MIR from the HIR, tolir lowers the MIR to the LIR of ir/, and the
# emitters write the LIR as assembly.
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
    layout:Layout
    mir:Mir
    tomir:ToMir
    ir:Ir
    tolir:ToLir
    emitters:Emitters
    driver:Driver
)

failures=0
fail() {
    echo "FAIL  layers: $*" >&2
    failures=$((failures + 1))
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
    while IFS= read -r file; do
        rel="${file#"$compiler"/}"
        while IFS= read -r ns; do
            [[ "$ns" == "CkLang.Compiler.$own" || "$ns" == "CkLang.Compiler.$own."* ]] ||
                fail "$rel declares namespace $ns, outside its layer CkLang.Compiler.$own"
        done < <(grep -oE '^[[:space:]]*namespace[[:space:]]+[A-Za-z0-9_.]+' "$file" | awk '{print $2}')
        for later in "${LAYERS[@]:$((i + 1))}"; do
            name="${later#*:}"
            while IFS= read -r hit; do
                fail "$rel:${hit%%:*}: $own names the later layer $name"
            done < <(grep -nE -e "CkLang\.Compiler\.$name([^A-Za-z0-9_]|\$)" \
                -e "(^|[^A-Za-z0-9_.])$name\." "$file" || true)
        done
    done < <(sources "$compiler/$folder")
done

while IFS= read -r file; do
    rel="${file#"$compiler"/}"
    [[ " ${known[*]} " == *" ${rel%%/*} "* ]] || fail "$rel lies in no layer folder"
done < <(sources "$compiler")

if [[ "$failures" -gt 0 ]]; then
    echo "check-layers: $failures failure(s)" >&2
    exit 1
fi
echo "check-layers: every layer names only earlier layers"
