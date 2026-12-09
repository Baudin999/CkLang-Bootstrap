using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;

namespace CkLang.Compiler.Resolve;

/// <summary>
/// Where a type is written, which decides what its value parameters do. A type that is set, as a `let`'s, a result's, a
/// coercion's or one an expression writes, may give the one value parameter of a type that declares exactly one by its
/// position, as `String&lt;16&gt;`; everywhere else each value parameter is named by its part, as
/// `String&lt;size: n&gt;`. A type that reads, as a parameter's type or an impl's head, binds a fresh name where it
/// stands alone, by what <see cref="Bind"/> declares for it: a value parameter where a part gives it, as `n` of
/// `List&lt;T, size: n&gt;`, and a type parameter where a type stands, as `T` there.
/// </summary>
public sealed class TypePlace
{
    private TypePlace(bool sets, Func<HirNamedType, HirTypeParameter?, Symbol>? bind, IReadOnlySet<string> parted)
    {
        Sets = sets;
        Bind = bind;
        Parted = parted;
    }

    /// <summary>A type that is set: a `let`'s, a constant's, a result's, a coercion's, or one an expression writes.</summary>
    public static TypePlace Setting { get; } = new(sets: true, bind: null, parted: new HashSet<string>());

    /// <summary>A type that neither is set nor binds: a field's, an alias's target, a guard's, a pattern's.</summary>
    public static TypePlace Naming { get; } = new(sets: false, bind: null, parted: new HashSet<string>());

    /// <summary>
    /// A type that reads what it is given and binds a fresh name that stands alone, by what <paramref name="bind"/>
    /// declares for it; a name of <paramref name="parted"/>, which a guard gives the parts of its traits, binds with its
    /// parts given, as `C` of `C&lt;size: n&gt;` where `C is Collection`.
    /// </summary>
    public static TypePlace Reading(Func<HirNamedType, HirTypeParameter?, Symbol> bind, IReadOnlySet<string> parted) => new(sets: false, bind, parted);

    /// <summary>Whether a value parameter may stand alone here, where its type declares exactly one.</summary>
    public bool Sets { get; }

    /// <summary>
    /// What a fresh name declares, given the value parameter of the part it gives, or null where it stands for a type;
    /// null where no name binds.
    /// </summary>
    public Func<HirNamedType, HirTypeParameter?, Symbol>? Bind { get; }

    /// <summary>The names a guard gives parts, each of which binds with its parts given; none where no name binds.</summary>
    public IReadOnlySet<string> Parted { get; }
}
