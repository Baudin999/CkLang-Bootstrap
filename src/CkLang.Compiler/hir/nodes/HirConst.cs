namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`const name: Type = value;`</summary>
public sealed class HirConst(HirSpan span, HirBinding binding) : HirItem(span)
{
    public HirBinding Binding { get; } = binding;

    protected override IEnumerable<HirNode?> Parts() => [Binding];

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitConst(this);
}
