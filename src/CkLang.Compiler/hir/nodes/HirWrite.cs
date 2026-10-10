namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`place with mut value;`, a write in place of a name, a field or a list slot.</summary>
public sealed class HirWrite : HirStatement
{
    public required HirExpression Target { get; init; }

    public required HirExpression Value { get; init; }

    public override T Accept<T>(IHirStatementVisitor<T> visitor) => visitor.VisitWrite(this);
}
