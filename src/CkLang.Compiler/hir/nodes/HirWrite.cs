namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`mut place with value;`, a write in place of a name, a field or a list slot.</summary>
public sealed class HirWrite(HirSpan span, HirExpression target, HirExpression value) : HirStatement(span)
{
    public HirExpression Target { get; } = target;

    public HirExpression Value { get; } = value;

    protected override IEnumerable<HirNode?> Parts() => [Target, Value];

    public override T Accept<T>(IHirStatementVisitor<T> visitor) => visitor.VisitWrite(this);
}
