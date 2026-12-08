using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// `impl&lt;T&gt; Add&lt;…&gt; where … { fn add(…) … }`. An impl an `actor` desugars into names the actor's state, whose
/// fields its methods read and write by their bare names.
/// </summary>
public sealed class HirImpl(HirSpan span, HirParameterList<HirTypeParameter>? generics, HirType trait, HirWhere? @where, IReadOnlyList<HirFn> methods,
    HirState? state = null) : HirItem(span)
{
    public HirParameterList<HirTypeParameter>? Generics { get; } = generics;

    public HirType Trait { get; } = trait;

    /// <summary>
    /// The trait it implements at its types, as the source would write it: `Area&lt;Rect&gt;`, and so for an impl an
    /// actor desugars into, which no source writes. Every layer names an impl by it.
    /// </summary>
    public string Written => HirPrinter.Written(Trait);

    /// <summary>Its `where` clause, which the checker refuses, or null.</summary>
    public HirWhere? Where { get; } = @where;

    public IReadOnlyList<HirFn> Methods { get; } = methods;

    /// <summary>The state whose fields its methods read and write by their bare names, an item of its file of its own, or null.</summary>
    public HirState? State { get; } = state;

    /// <summary>
    /// Its type parameters, each owned by it, which every method of it takes first, ahead of its own. The checker writes
    /// it once, so its head and its methods name the same type parameters; a tree it refused holds null.
    /// </summary>
    public Slot<IReadOnlyList<TypeParameter>?> TypeParameters { get; } = Slot<IReadOnlyList<TypeParameter>?>.Abandonable(HirPass.Check, null);

    /// <summary>
    /// The type arguments it gives its trait, read with its type parameters, each a type or a size by its digits. The
    /// checker writes it once; a head it refused leaves it null, and its methods are read all the same.
    /// </summary>
    public Slot<IReadOnlyList<CkType>?> Arguments { get; } = new(HirPass.Check, null);

    protected override IEnumerable<HirNode?> Parts() => [Generics, Trait, Where, .. Methods];

    protected override IEnumerable<IHirSlot> Slots() => [TypeParameters, Arguments];

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitImpl(this);
}
