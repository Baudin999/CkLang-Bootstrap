using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Types;

/// <summary>
/// How an impl a newtype inherits from its representation reads at the newtype. A newtype has every impl its
/// representation has, unless it declares an impl of that trait itself: wherever the representation stands as a type
/// the impl's head or a method's signature names, the newtype stands, so the inherited impl answers in the newtype's
/// name, as `impl Add&lt;i64, i64, i64&gt;` answers `Add&lt;Meters, Meters, Meters&gt;` for `newtype Meters = Int`.
/// Where the representation stands is read through the newtype's <see cref="DistinctType.Standing"/>, so
/// `Decimal&lt;q&gt;` reads as `Price&lt;q&gt;` for `newtype Price&lt;p: Size&gt; = Decimal&lt;p&gt;`. A newtype over a
/// newtype inherits what its representation inherited: each of <see cref="Steps"/> is the instance of one newtype a
/// lookup met, the outermost first, each over the next. <see cref="None"/> takes no step: an impl's own.
/// </summary>
public sealed record Inheritance(IReadOnlyList<DistinctType> Steps)
{
    /// <summary>The reading of an impl at the types it is declared at, which changes no type.</summary>
    public static readonly Inheritance None = new([]);

    /// <summary>
    /// The one step through the first newtype among <paramref name="types"/>, the types a lookup is at, when every place
    /// they hold its representation holds the newtype instead: `Meters` and `Meters` read as `i64` and `i64`, while
    /// `Meters` and `i64` inherit nothing, since a Meters is not an i64. Null where none is a newtype.
    /// </summary>
    public static Inheritance? Over(IReadOnlyList<CkType> types)
    {
        if (types.OfType<DistinctType>().FirstOrDefault() is not { } newtype)
        {
            return null;
        }

        var step = new Inheritance([newtype]);
        foreach (var type in types)
        {
            if (step.Read(step.Down(type)) != type)
            {
                return null;
            }
        }

        return step;
    }

    /// <summary>The newtype of the outermost step, which a lookup met first.</summary>
    public DistinctType Outer => Steps[0];

    /// <summary>These steps over <paramref name="inner"/>, the steps the representation inherited its impl through.</summary>
    public Inheritance Through(Inheritance inner) => new([.. Steps, .. inner.Steps]);

    /// <summary>Each of <paramref name="types"/> as <see cref="Down(CkType)"/> reads it.</summary>
    public IReadOnlyList<CkType> Down(IReadOnlyList<CkType> types) => [.. types.Select(Down)];

    /// <summary>
    /// <paramref name="type"/> at the impl that answers: an instance of each step's newtype read as its representation,
    /// step by step from the outermost, and any other type as it is.
    /// </summary>
    public CkType Down(CkType type)
    {
        var down = type;
        foreach (var step in Steps)
        {
            if (down is DistinctType distinct && distinct.Declaration == step.Declaration)
            {
                down = distinct.Representation;
            }
        }

        return down;
    }

    /// <summary>
    /// <paramref name="type"/>, a type the impl names at its representation, read at the newtype: each step from the
    /// innermost out sets its newtype where its representation stands.
    /// </summary>
    public CkType Read(CkType type)
    {
        var read = type;
        for (var at = Steps.Count - 1; at >= 0; at--)
        {
            read = Up(Steps[at], read);
        }

        return read;
    }

    /// <summary>
    /// <paramref name="type"/> with <paramref name="newtype"/> where its representation stands: the type itself, or a
    /// side of a union, each a value's type.
    /// </summary>
    private static CkType Up(DistinctType newtype, CkType type)
    {
        if (Instance(newtype, type) is { } instance)
        {
            return instance;
        }

        if (type is UnionType union)
        {
            return UnionType.Of(union.Sides.Select(side => Up(newtype, side)), out _) ?? union;
        }

        return type;
    }

    /// <summary>
    /// The instance of <paramref name="newtype"/>'s declaration whose representation <paramref name="type"/> is: its
    /// standing representation pins each value parameter it holds, and any other takes the number of
    /// <paramref name="newtype"/>, the instance the lookup met. Null where <paramref name="type"/> is no representation of
    /// it.
    /// </summary>
    private static DistinctType? Instance(DistinctType newtype, CkType type)
    {
        var pinned = Substitution.Pinned(newtype.Arguments.Count, newtype.Standing, type);
        IReadOnlyList<CkType> arguments = [.. pinned.Select((argument, place) => argument ?? newtype.Arguments[place])];
        var at = new Substitution(new Dictionary<HirNode, IReadOnlyList<CkType?>> { [newtype.Declaration] = arguments });
        if (newtype.Standing.Accept(at) != type)
        {
            return null;
        }

        return newtype with { Representation = type, Arguments = arguments, Alias = null, Through = null };
    }
}
