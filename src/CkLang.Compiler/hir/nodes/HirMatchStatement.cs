namespace CkLang.Compiler.Hir.Nodes;

/// <summary>A `match` whose value is unused: none of its arms answers a value.</summary>
public sealed class HirMatchStatement : HirStatement
{
    public required HirMatch Match { get; init; }

    public override T Accept<T>(IHirStatementVisitor<T> visitor) => visitor.VisitMatchStatement(this);
}
