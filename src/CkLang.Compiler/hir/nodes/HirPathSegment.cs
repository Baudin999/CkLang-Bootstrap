using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>One name of a path and the type arguments it carries.</summary>
public sealed class HirPathSegment : HirNode
{
    public required Token Name { get; init; }

    /// <summary>Its type arguments, or null when it writes none.</summary>
    public IReadOnlyList<HirTypeArgument>? Arguments { get; init; }
}
