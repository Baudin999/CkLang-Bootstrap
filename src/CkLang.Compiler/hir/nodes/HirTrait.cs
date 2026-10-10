namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`trait Add&lt;A, B, R&gt; { fn add(a: A, b: B) -&gt; R }`.</summary>
public sealed class HirTrait(HirSpan span, HirTypeHead head, HirComposes? composes, IReadOnlyList<HirFn> methods) : HirItem(span)
{
    public HirTypeHead Head { get; } = head;

    public HirComposes? Composes { get; } = composes;

    public IReadOnlyList<HirFn> Methods { get; } = methods;

    protected override IEnumerable<HirNode?> Parts() => [Head, Composes, .. Methods];

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitTrait(this);
}
