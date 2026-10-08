using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// What a guard gives a type parameter, one of two forms and never both: a union of floor types, `i32 or i64`, made by
/// <see cref="Union"/>, or the traits it joins, `Area and Sides`, made by <see cref="Giving"/>. An unguarded type
/// parameter's guard is <see cref="None"/>, which gives no trait.
/// </summary>
public sealed record TypeGuard
{
    private const string Or = " or ";
    private const string And = " and ";

    public static readonly TypeGuard None = new();

    private TypeGuard()
    {
    }

    public IReadOnlyList<CkType> Members { get; private init; } = [];

    public IReadOnlyList<TraitDecl> Traits { get; private init; } = [];

    /// <summary>Whether this guard is a union of floor types, which a `match` narrows to one member.</summary>
    public bool IsUnion => Members.Count > 0;

    /// <summary>The guard as written, as `i32 or i64` or `Area and Sides`.</summary>
    public string Written => IsUnion ? string.Join(Or, Members) : string.Join(And, Traits.Select(trait => trait.Name.Text));

    public static TypeGuard Union(IReadOnlyList<CkType> members) => new() { Members = members };

    public static TypeGuard Giving(IReadOnlyList<TraitDecl> traits) => new() { Traits = traits };

    /// <summary>
    /// Whether every type <paramref name="narrower"/> admits, this guard admits too: each of its members a member of
    /// this union, or each trait of this guard one it gives.
    /// </summary>
    public bool Holds(TypeGuard narrower) =>
        IsUnion ? narrower.IsUnion && narrower.Members.All(Members.Contains) : Traits.All(narrower.Traits.Contains);
}
