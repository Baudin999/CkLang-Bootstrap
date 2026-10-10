using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>A written type: `Int`, `List&lt;Person, 12&gt;`, or `Fn(Int) -&gt; Bool`. The checker resolves it.</summary>
public sealed class HirType : HirNode
{
    public required Token Name { get; init; }

    /// <summary>Its arguments, or null when it writes none.</summary>
    public IReadOnlyList<HirTypeArgument>? Arguments { get; init; }

    /// <summary>The signature after `Fn`, or null.</summary>
    public HirFnType? Function { get; init; }
}
