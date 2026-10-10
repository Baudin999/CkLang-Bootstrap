using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`effect File, Clock` after a function's result.</summary>
public sealed class HirEffectRow : HirNode
{
    public required Token Keyword { get; init; }

    /// <summary>Each effect, a name or a path.</summary>
    public required IReadOnlyList<HirExpression> Effects { get; init; }
}
