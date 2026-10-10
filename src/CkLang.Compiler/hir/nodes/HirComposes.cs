using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`composes Sized&lt;String, size&gt;, Equals`.</summary>
public sealed class HirComposes : HirNode
{
    public required Token Keyword { get; init; }

    public required IReadOnlyList<HirTypeArgument> Traits { get; init; }
}
