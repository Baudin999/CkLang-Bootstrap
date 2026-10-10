using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`(a: A)`, `&lt;T, size: Size&gt;` or `{ name: T }`: parameters of one kind, with the token that opens them.</summary>
public sealed class HirParameterList<TParameter>(HirSpan span, Token open, IReadOnlyList<TParameter> parameters) : HirNode(span)
    where TParameter : HirParameter
{
    /// <summary>The token that opens the list, which a refusal points at and which tells `(v)` from `{ a, b }` in a pattern.</summary>
    public Token Open { get; } = open;

    public IReadOnlyList<TParameter> Parameters { get; } = parameters;

    protected override IEnumerable<HirNode?> Parts() => [.. Parameters];
}
