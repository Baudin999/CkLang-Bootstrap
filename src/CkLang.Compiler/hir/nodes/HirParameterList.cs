using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`(a: A)`, `&lt;T, size: Size&gt;` or `{ name: T }`: parameters, with the token that opens them.</summary>
public sealed class HirParameterList : HirNode
{
    public required Token Open { get; init; }

    public required IReadOnlyList<HirParameter> Parameters { get; init; }
}
