using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// What a guard gives a type parameter, one of five forms, a record each: none, <see cref="NoGuard"/>, which gives
/// nothing; a union of floor types, `i32 or i64`, <see cref="UnionGuard"/>; the traits it joins, `Area and Sides`, each
/// of which a type has, <see cref="GivingGuard"/>; a union of traits, `Area or Sides`, at least one of which a type
/// has, <see cref="EitherGuard"/>; or the bare generic `List`, which every instance `List&lt;E, N&gt;` is,
/// <see cref="InstancesGuard"/>. Each form answers what a guard is by itself, and a site outside that tells the forms
/// apart visits them through <see cref="ITypeGuardVisitor{T}"/>, so a new form is a compile error at each. An arm or a
/// test names a narrower guard: a union of the one type it names, or the traits it joins.
/// </summary>
public abstract record TypeGuard
{
    protected const string Or = " or ";

    public static readonly TypeGuard None = new NoGuard();

    /// <summary>`List`, bare: every instance of the generic List, `String&lt;N&gt;` too, which is `List&lt;byte, N&gt;`.</summary>
    public static readonly TypeGuard Instances = new InstancesGuard();

    /// <summary>The guard as written, as `i32 or i64`, `Area and Sides` or `Area or Sides`.</summary>
    public abstract string Written { get; }

    /// <summary>
    /// The traits a type parameter of this guard has where the tests around it prove <paramref name="proved"/>: each of
    /// its traits joined by `and`, and of a union of traits the proved ones alone, in the guard's order.
    /// </summary>
    public abstract IReadOnlyList<TraitDecl> Given(IEnumerable<TraitDecl> proved);

    /// <summary>
    /// Whether this guard admits <paramref name="at"/>, a concrete type: any list for the bare `List`, a member of a union, or a type
    /// <paramref name="roster"/> holds an impl of each trait at, of at least one for a union of traits. An arm or a test
    /// that names a narrower guard matches each type that guard admits.
    /// </summary>
    public abstract bool Admits(CkType at, TraitRoster roster);

    /// <summary>
    /// Whether every type <paramref name="narrower"/> admits, this guard admits too, where a type parameter of it has
    /// <paramref name="given"/>: the bare `List` of the bare `List`; each of its members a member of this union; each trait of this guard one given; or,
    /// for a union of traits, each trait of a narrower union, or at least one trait given.
    /// </summary>
    public abstract bool Holds(TypeGuard narrower, IReadOnlyList<TraitDecl> given);

    /// <summary>
    /// The traits of this guard <paramref name="roster"/> holds no impl of at <paramref name="at"/> that a refusal names:
    /// the first one each of which a type needs, or every one of a union of traits; none for a guard of no traits.
    /// </summary>
    public abstract IReadOnlyList<TraitDecl> Lacking(CkType at, TraitRoster roster);

    public abstract T Accept<T>(ITypeGuardVisitor<T> visitor);

    /// <summary>Each of <paramref name="traits"/> <paramref name="roster"/> holds no impl of at <paramref name="at"/>, in their order.</summary>
    protected static IEnumerable<TraitDecl> Without(IReadOnlyList<TraitDecl> traits, CkType at, TraitRoster roster) =>
        traits.Where(trait => roster.Impl(trait.Name.Text, at) is null);
}
