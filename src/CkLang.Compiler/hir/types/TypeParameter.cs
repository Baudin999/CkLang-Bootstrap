using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Types;

/// <summary>
/// `T` in `fn id&lt;T&gt;(t: T) -&gt; T`: a type parameter of a generic function, or of an impl, `impl&lt;T&gt;`, whose every
/// method takes it first, ahead of its own, known by its <see cref="Owner"/>, the <see cref="HirFn"/> or
/// <see cref="HirImpl"/> that declares it, and <see cref="Index"/>, its place among the type parameters of each function
/// that takes it, of the <see cref="Arity"/> its owner's list holds. The body is checked once, with T standing for every type a call
/// may give it. T gets nothing for free: an unguarded T is held, passed and returned and nothing else, except inside a
/// test that proves a trait of it, `if t is Area` or an arm's `where T is Area`, which each specialisation decides. Its
/// <see cref="Guard"/> gives T what it names, in one of the forms <see cref="TypeGuard"/> lists. Each call pins T to the
/// type its arguments have, and lowering specialises the body to that type.
/// </summary>
public sealed record TypeParameter(HirNode Owner, int Index, int Arity, string Name, TypeGuard Guard) : CkType
{
    /// <summary>How a message names <see cref="Owner"/>: a function by its name, an impl by the trait it implements as written.</summary>
    public string OwnerName => Owner switch
    {
        HirFn fn => fn.Name.Text,
        HirImpl impl => impl.Written,
        { } other => throw new InvalidOperationException($"a type parameter is owned by `{other}`, which is no function and no impl"),
    };

    /// <summary>
    /// Whether this type parameter is the element of the type parameter of its <see cref="Owner"/> and
    /// <see cref="Index"/>, guarded by the bare `List`: each specialisation makes it the element of the list that one
    /// stands for.
    /// </summary>
    public bool IsElement { get; init; }

    /// <summary>
    /// The type of the number this parameter stands for when it is a value parameter, as `Size` for `p` of
    /// `impl&lt;p&gt; Add&lt;Decimal&lt;p&gt;, …&gt;`, which its owner's head or signature writes where a declaration takes a
    /// number; null for a type parameter. A value parameter is pinned to a <see cref="ValueArgument"/>, never to a type.
    /// </summary>
    public CkType? Value { get; init; }

    public override T Accept<T>(ICkTypeVisitor<T> visitor) => visitor.VisitParameter(this);

    public override string ToString() => IsElement ? $"element of {Name}" : Name;

    /// <summary>
    /// The type parameter <paramref name="type"/> is when a `match` tests which type it is: its guard lists its members,
    /// or is a bare generic, `List` or `Option`, whose instances an arm names one at a time; else null.
    /// </summary>
    public static TypeParameter? Guarding(CkType type) =>
        type is TypeParameter parameter && parameter.Guard.Accept(ByType.Instance) ? parameter : null;

    /// <summary>
    /// The type parameter <paramref name="type"/> is when an arm or a test may prove its traits: a guard joins its traits
    /// with `or`, or it is unguarded, and gets a trait only where a test of it holds; else null.
    /// </summary>
    public static TypeParameter? Choosing(CkType type) => type is TypeParameter { Guard: EitherGuard or NoGuard } parameter ? parameter : null;

    /// <summary>
    /// The type parameter <paramref name="type"/> is when an arm or an `is` test tests its type, a union of members or of
    /// traits, or the traits of an unguarded one, which each specialisation decides; else null.
    /// </summary>
    public static TypeParameter? Testing(CkType type) => Guarding(type) ?? Choosing(type);

    /// <summary>Whether a `match` on a type parameter of each guard tests which type it is: a union's members, or a bare generic's instances.</summary>
    private sealed class ByType : ITypeGuardVisitor<bool>
    {
        public static readonly ByType Instance = new();

        public bool VisitNone(NoGuard none) => false;

        public bool VisitUnion(UnionGuard union) => true;

        public bool VisitGiving(GivingGuard giving) => false;

        public bool VisitEither(EitherGuard either) => false;

        public bool VisitInstances(InstancesGuard instances) => true;
    }
}
