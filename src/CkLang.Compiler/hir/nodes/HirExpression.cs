namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// An expression: it has a value. Parentheses are gone from the HIR; an expression written inside them is
/// <see cref="Grouped"/>, and its span covers them, so a message quotes and points at what was written.
/// </summary>
public abstract class HirExpression : HirNode
{
    /// <summary>Whether parentheses were written around it.</summary>
    public bool Grouped { get; init; }

    public abstract T Accept<T>(IHirExpressionVisitor<T> visitor);
}
