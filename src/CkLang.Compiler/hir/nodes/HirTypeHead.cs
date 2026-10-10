using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`Shape` or `List&lt;T, size: Size&gt;`: the type a declaration declares, with its type parameters.</summary>
public sealed class HirTypeHead(HirSpan span, Token name, HirParameterList? generics) : HirNode(span)
{
    public Token Name { get; } = name;

    /// <summary>The type parameters, or null when none are written.</summary>
    public HirParameterList? Generics { get; } = generics;

    protected override IEnumerable<HirNode?> Parts() => [Generics];
}
