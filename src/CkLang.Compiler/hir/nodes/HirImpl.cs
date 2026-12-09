using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// `impl Add&lt;…&gt; where … { bar: 3 fn add(…) … }`: the value it fixes for each field of its trait, and its
/// methods. An impl an `actor` desugars into names the actor's state, whose fields its methods read and write by their
/// bare names.
/// </summary>
public sealed class HirImpl(HirSpan span, HirType trait, HirWhere? @where, IReadOnlyList<HirPart> fields,
    IReadOnlyList<HirFn> methods, HirState? state = null) : HirItem(span)
{
    public HirType Trait { get; } = trait;

    /// <summary>
    /// The trait it implements at its types, as the source would write it: `Area&lt;Rect&gt;`, and so for an impl an
    /// actor desugars into, which no source writes. Every layer names an impl by it.
    /// </summary>
    public string Written => HirPrinter.Written(Trait);

    /// <summary>Its `where` clause, which the checker refuses, or null.</summary>
    public HirWhere? Where { get; } = @where;

    /// <summary>The value it fixes for each field of its trait, as `bar: 3` or `size: n`, each a part of its trait.</summary>
    public IReadOnlyList<HirPart> Fields { get; } = fields;

    public IReadOnlyList<HirFn> Methods { get; } = methods;

    /// <summary>The state whose fields its methods read and write by their bare names, an item of its file of its own, or null.</summary>
    public HirState? State { get; } = state;

    /// <summary>
    /// The type parameters its head binds where it first names them, as `p` of `impl Ord&lt;Decimal&lt;places:
    /// p&gt;&gt;` and `E` of `impl Cut&lt;List&lt;E, size: m&gt;&gt;`. The resolver makes them.
    /// </summary>
    public Slot<IReadOnlyList<HirTypeParameter>> Bound { get; } = new(HirPass.Resolve, []);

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

    /// <summary>
    /// The value it fixes for each field of its trait, in the order the trait declares them, read with its type
    /// parameters, each a number, a variant or a value parameter of it. The checker writes it once with its head.
    /// </summary>
    public Slot<IReadOnlyList<CkType>?> Values { get; } = new(HirPass.Check, null);

    protected override IEnumerable<HirNode?> Parts() => [Trait, Where, .. Fields, .. Methods];

    protected override IEnumerable<IHirSlot> Slots() => [Bound, TypeParameters, Arguments, Values];

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitImpl(this);
}
