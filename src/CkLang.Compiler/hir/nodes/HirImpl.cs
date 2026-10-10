namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`impl&lt;T&gt; Add&lt;…&gt; where … { fn add(…) … }`.</summary>
public sealed class HirImpl(HirSpan span, HirParameterList<HirTypeParameter>? generics, HirType trait, HirWhere? @where, IReadOnlyList<HirFn> methods) : HirItem(span)
{
    public HirParameterList<HirTypeParameter>? Generics { get; } = generics;

    public HirType Trait { get; } = trait;

    /// <summary>Its `where` clause, which the checker refuses, or null.</summary>
    public HirWhere? Where { get; } = @where;

    public IReadOnlyList<HirFn> Methods { get; } = methods;

    protected override IEnumerable<HirNode?> Parts() => [Generics, Trait, Where, .. Methods];

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitImpl(this);
}
