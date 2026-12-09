namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`greet("world");`, a call written as a statement, whose result no one reads. The checker refuses it unless the call answers Unit.</summary>
public sealed class HirCallStatement(HirSpan span, HirCall call) : HirStatement(span)
{
    public HirCall Call { get; } = call;

    protected override IEnumerable<HirNode?> Parts() => [Call];

    public override T Accept<T>(IHirStatementVisitor<T> visitor) => visitor.VisitCallStatement(this);
}
