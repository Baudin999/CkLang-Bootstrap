namespace CkLang.Compiler.Hir.Nodes;

/// <summary>Writes one element of the comprehension around it. Its span is synthetic: it points at the element's value, or where the value is missing.</summary>
public sealed class HirYield : HirStatement
{
    /// <summary>The element, or null when the comprehension's body ends without one.</summary>
    public HirExpression? Value { get; init; }

    public override T Accept<T>(IHirStatementVisitor<T> visitor) => visitor.VisitYield(this);
}
