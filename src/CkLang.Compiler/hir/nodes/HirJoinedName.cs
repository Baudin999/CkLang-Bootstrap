using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>A name after the first in a pattern on traits, with the word that joins it, as `and Sides`.</summary>
public sealed class HirJoinedName(HirSpan span, Token joiner, Token name) : HirNode(span)
{
    public Token Joiner { get; } = joiner;

    public Token Name { get; } = name;

    protected override IEnumerable<HirNode?> Parts() => [];
}
