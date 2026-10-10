namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// An expression: it has a value. Parentheses are gone from the HIR; an expression written inside them is
/// <see cref="Grouped"/>, and its span covers the outermost pair, so a message quotes and points at what was written.
/// </summary>
public abstract class HirExpression(HirSpan span) : HirNode(span)
{
    /// <summary>The span of the outermost parentheses written around it, or null.</summary>
    private HirSpan? _parens;

    /// <summary>The text it was written as: its own, or the outermost parentheses around it, synthetic when it is.</summary>
    public override HirSpan Span => _parens ?? base.Span;

    /// <summary>Whether parentheses were written around it.</summary>
    public bool Grouped => _parens is not null;

    public abstract T Accept<T>(IHirExpressionVisitor<T> visitor);

    /// <summary>
    /// Marks it as written inside <paramref name="parens"/>, the outermost pair around it. The builder calls this once,
    /// on the node it has just built and nothing else holds yet.
    /// </summary>
    internal void Group(HirSpan parens)
    {
        if (_parens is not null)
        {
            throw new InvalidOperationException("an expression is grouped once, by its outermost parentheses");
        }

        _parens = parens with { Synthetic = base.Span.Synthetic };
    }
}
