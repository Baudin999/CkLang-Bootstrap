namespace CkLang.Compiler.Hir.Nodes;

/// <summary>An `if` whose value is unused: it needs no `else`, and its branches answer no value.</summary>
public sealed class HirIfStatement : HirStatement
{
    public required HirIf If { get; init; }

    public override T Accept<T>(IHirStatementVisitor<T> visitor) => visitor.VisitIfStatement(this);
}
