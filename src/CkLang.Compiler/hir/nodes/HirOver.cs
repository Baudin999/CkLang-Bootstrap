namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`for n in l` or `for (n, i) in l`: once per element of a sized list, or once per number below a known N.</summary>
public sealed class HirOver : HirLoopHead
{
    public required HirLoopVariable Value { get; init; }

    /// <summary>The element's index, or null.</summary>
    public HirLoopVariable? Index { get; init; }

    public required HirExpression Iterable { get; init; }

    public override T Accept<T>(IHirLoopHeadVisitor<T> visitor) => visitor.VisitOver(this);
}
