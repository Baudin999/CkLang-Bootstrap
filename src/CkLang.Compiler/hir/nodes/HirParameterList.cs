using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`(a: A)`, `&lt;T, size: Size&gt;` or `{ name: T }`: parameters, with the token that opens them.</summary>
public sealed class HirParameterList(HirSpan span, Token open, IReadOnlyList<HirParameter> parameters) : HirNode(span)
{
    /// <summary>The token that opens the list, which a refusal points at and which tells `(v)` from `{ a, b }` in a pattern.</summary>
    public Token Open { get; } = open;

    public IReadOnlyList<HirParameter> Parameters { get; } = parameters;

    protected override IEnumerable<HirNode?> Parts() => [.. Parameters];
}
