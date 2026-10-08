using System.Collections.Immutable;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// What a guard gives a type parameter, one of three forms and never two: a union of floor types, `i32 or i64`, made by
/// <see cref="Union"/>; the traits it joins, `Area and Sides`, each of which a type has, made by <see cref="Giving"/>;
/// or a union of traits, `Area or Sides`, at least one of which a type has, made by <see cref="Either"/>. Only these set
/// any. An unguarded type parameter's guard is <see cref="None"/>, which gives no trait.
/// </summary>
public sealed record TypeGuard
{
    private const string Or = " or ";
    private const string And = " and ";

    public static readonly TypeGuard None = new();

    public IReadOnlyList<CkType> Members { get; private init; } = [];

    /// <summary>The traits the guard names: each one a type has, or at least one when <see cref="IsChoice"/>.</summary>
    public IReadOnlyList<TraitDecl> Traits { get; private init; } = [];

    /// <summary>Whether this guard is a union of floor types, which a `match` narrows to one member.</summary>
    public bool IsUnion => Members.Count > 0;

    /// <summary>Whether this guard is a union of traits, which gives none until an arm or a test proves one.</summary>
    public bool IsChoice { get; private init; }

    /// <summary>The guard as written, as `i32 or i64`, `Area and Sides` or `Area or Sides`.</summary>
    public string Written => IsUnion ? string.Join(Or, Members) : string.Join(IsChoice ? Or : And, Traits.Select(trait => trait.Name.Text));

    public static TypeGuard Union(IReadOnlyList<CkType> members) => new() { Members = members };

    public static TypeGuard Giving(IReadOnlyList<TraitDecl> traits) => new() { Traits = traits };

    public static TypeGuard Either(IReadOnlyList<TraitDecl> traits) => new() { Traits = traits, IsChoice = true };

    /// <summary>
    /// The traits a type parameter of this guard has where the tests around it prove <paramref name="proved"/>: each of
    /// its traits joined by `and`, and of a union of traits the proved ones alone, in the guard's order.
    /// </summary>
    public IReadOnlyList<TraitDecl> Given(IReadOnlySet<TraitDecl> proved) => IsChoice ? [.. Traits.Where(proved.Contains)] : Traits;

    /// <summary>
    /// Whether every type <paramref name="narrower"/> admits, this guard admits too: each of its members a member of
    /// this union; each trait of this guard one it gives; or, for a union of traits, at least one trait it gives, or
    /// each trait of a narrower union.
    /// </summary>
    public bool Holds(TypeGuard narrower) =>
        IsUnion ? narrower.IsUnion && narrower.Members.All(Members.Contains)
        : !IsChoice ? Traits.All(narrower.Given(ImmutableHashSet<TraitDecl>.Empty).Contains)
        : narrower.IsChoice ? narrower.Traits.All(Traits.Contains)
        : narrower.Traits.Any(Traits.Contains);
}
