namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`Fn(Int, Int) -&gt; Bool`, the type of a lambda.</summary>
public sealed class HirFnType(HirSpan span, IReadOnlyList<HirType> parameters, HirType result) : HirType(span)
{
    public IReadOnlyList<HirType> Parameters { get; } = parameters;

    public HirType Result { get; } = result;

    protected override IEnumerable<HirNode?> Parts() => [.. Parameters, Result];

    public override T Accept<T>(IHirTypeVisitor<T> visitor) => visitor.VisitFunction(this);
}
