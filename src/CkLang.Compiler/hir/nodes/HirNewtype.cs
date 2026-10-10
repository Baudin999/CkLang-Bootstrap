namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`newtype List&lt;T, size: Size&gt; composes Collection&lt;T, size&gt;`.</summary>
public sealed class HirNewtype(HirSpan span, HirTypeHead head, HirComposes composes) : HirItem(span)
{
    public HirTypeHead Head { get; } = head;

    public HirComposes Composes { get; } = composes;

    protected override IEnumerable<HirNode?> Parts() => [Head, Composes];

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitNewtype(this);
}
