using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// What a guard gives a type parameter, one of four forms and never two: a union of floor types, `i32 or i64`, made by
/// <see cref="Union"/>; the traits it joins, `Area and Sides`, each of which a type has, made by <see cref="Giving"/>;
/// a union of traits, `Area or Sides`, at least one of which a type has, made by <see cref="Either"/>; or the bare
/// generic `List`, which every instance `List&lt;E, N&gt;` is, <see cref="Lists"/>. Only these set any. An unguarded type
/// parameter's guard is <see cref="None"/>, which gives no trait. An arm or a test names a narrower guard: a union of
/// the one type it names, or the traits it joins.
/// </summary>
public sealed record TypeGuard
{
    private const string Or = " or ";
    private const string And = " and ";

    public static readonly TypeGuard None = new();

    /// <summary>`List`, bare: every instance of the generic List, `String&lt;N&gt;` too, which is `List&lt;byte, N&gt;`.</summary>
    public static readonly TypeGuard Lists = new() { IsBareList = true };

    public IReadOnlyList<CkType> Members { get; private init; } = [];

    /// <summary>The traits the guard names: each one a type has, or at least one when <see cref="IsChoice"/>.</summary>
    public IReadOnlyList<TraitDecl> Traits { get; private init; } = [];

    /// <summary>Whether this guard is a union of floor types, which a `match` narrows to one member.</summary>
    public bool IsUnion => Members.Count > 0;

    /// <summary>Whether this guard is a union of traits, which gives none until an arm or a test proves one.</summary>
    public bool IsChoice { get; private init; }

    /// <summary>
    /// Whether this guard is the bare `List`, which gives what every instance has, its elements to iterate, and which a
    /// `match` narrows to one instance.
    /// </summary>
    public bool IsBareList { get; private init; }

    /// <summary>The guard as written, as `i32 or i64`, `Area and Sides` or `Area or Sides`.</summary>
    public string Written => IsBareList ? ListType.ListName : IsUnion ? string.Join(Or, Members) : string.Join(IsChoice ? Or : And, Traits.Select(trait => trait.Name.Text));

    public static TypeGuard Union(IReadOnlyList<CkType> members) => new() { Members = members };

    public static TypeGuard Giving(IReadOnlyList<TraitDecl> traits) => new() { Traits = traits };

    public static TypeGuard Either(IReadOnlyList<TraitDecl> traits) => new() { Traits = traits, IsChoice = true };

    /// <summary>
    /// The traits a type parameter of this guard has where the tests around it prove <paramref name="proved"/>: each of
    /// its traits joined by `and`, and of a union of traits the proved ones alone, in the guard's order.
    /// </summary>
    public IReadOnlyList<TraitDecl> Given(IEnumerable<TraitDecl> proved) => IsChoice ? [.. Traits.Intersect(proved)] : Traits;

    /// <summary>
    /// Whether this guard admits <paramref name="at"/>, a concrete type: any list for the bare `List`, a member of a union, or a type
    /// <paramref name="roster"/> holds an impl of each trait at, of at least one for a union of traits. An arm or a test
    /// that names a narrower guard matches each type that guard admits.
    /// </summary>
    public bool Admits(CkType at, TraitRoster roster) =>
        IsBareList ? at is ListType : IsUnion ? Members.Contains(at) : Lacking(at, roster) is var lacking && (IsChoice ? lacking.Count < Traits.Count : lacking.Count == 0);

    /// <summary>Each trait of this guard <paramref name="roster"/> holds no impl of at <paramref name="at"/>, in the guard's order.</summary>
    public IReadOnlyList<TraitDecl> Lacking(CkType at, TraitRoster roster) => [.. Traits.Where(trait => roster.Impl(trait.Name.Text, at) is null)];

    /// <summary>
    /// Whether every type <paramref name="narrower"/> admits, this guard admits too, where a type parameter of it has
    /// <paramref name="given"/>: the bare `List` of the bare `List`; each of its members a member of this union; each trait of this guard one given; or,
    /// for a union of traits, each trait of a narrower union, or at least one trait given.
    /// </summary>
    public bool Holds(TypeGuard narrower, IReadOnlyList<TraitDecl> given) =>
        IsBareList ? narrower.IsBareList
        : IsUnion ? narrower.IsUnion && narrower.Members.All(Members.Contains)
        : !IsChoice ? Traits.All(given.Contains)
        : (narrower.IsChoice && narrower.Traits.All(Traits.Contains)) || given.Any(Traits.Contains);
}
