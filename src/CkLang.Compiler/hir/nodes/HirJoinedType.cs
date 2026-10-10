using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>A type after the first of a guard, with the word that joins it, as `or i16`.</summary>
public sealed class HirJoinedType(HirSpan span, Token joiner, HirType type) : HirNode(span)
{
    /// <summary>`and` or `or`.</summary>
    public Token Joiner { get; } = joiner;

    public HirType Type { get; } = type;

    protected override IEnumerable<HirNode?> Parts() => [Type];
}
