namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`s is P` or `s is not P`, a type test that answers a Bool.</summary>
public sealed class HirTypeTest : HirExpression
{
    public required HirExpression Subject { get; init; }

    /// <summary>Whether `not` negates the test.</summary>
    public required bool Negated { get; init; }

    /// <summary>The case tested, read as a match arm reads its pattern.</summary>
    public required HirPattern Pattern { get; init; }

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitTypeTest(this);
}
