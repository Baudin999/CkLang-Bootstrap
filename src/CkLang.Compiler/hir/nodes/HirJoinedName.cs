using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>A name after the first in a pattern on traits, with the word that joins it, as `and Sides`.</summary>
public sealed class HirJoinedName : HirNode
{
    public required Token Joiner { get; init; }

    public required Token Name { get; init; }
}
