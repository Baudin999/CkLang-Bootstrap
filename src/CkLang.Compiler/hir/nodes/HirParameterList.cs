using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`(a: A)`, `&lt;T, size: Size&gt;` or `{ name: T }`: parameters of one kind, with the token that opens them.</summary>
public sealed class HirParameterList<TParameter>(HirSpan span, Token open, IReadOnlyList<TParameter> parameters) : HirNode(span)
    where TParameter : HirParameter
{
    /// <summary>The token that opens the list, which a refusal points at.</summary>
    public Token Open { get; } = open;

    public IReadOnlyList<TParameter> Parameters { get; } = parameters;

    /// <summary>Whether the parameter at <paramref name="index"/> is mut, so a call lends it the place its argument names.</summary>
    public bool Lends(int index) => Parameters[index] is HirLocalParameter { IsMut: true };

    /// <summary>The <paramref name="arguments"/> of a call that its mut parameters take, in order: the places it lends.</summary>
    public IReadOnlyList<HirExpression> Lent(IReadOnlyList<HirExpression> arguments) => [.. arguments.Where((_, index) => Lends(index))];

    protected override IEnumerable<HirNode?> Parts() => [.. Parameters];
}
