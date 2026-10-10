using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>One argument inside `&lt;…&gt;`: a type, or an integer size.</summary>
public sealed class HirTypeArgument : HirNode
{
    public HirType? Type { get; init; }

    public Token? Size { get; init; }
}
