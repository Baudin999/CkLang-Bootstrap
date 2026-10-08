using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// A generic type named bare, `List` or `Option`: every instance of <paramref name="Generic"/>, `List&lt;E, N&gt;` with
/// `String&lt;N&gt;` among them, or `Option&lt;T&gt;` at every T. It gives what every instance has, the elements of a list to
/// iterate, and a `match` narrows it to one instance, as <paramref name="Example"/> names one.
/// </summary>
public sealed record InstancesGuard(string Generic, string Example) : TypeGuard
{
    /// <summary>The bare `List`, which every list is.</summary>
    public static readonly InstancesGuard Lists = new(ListType.ListName, $"{ListType.ListName}<i64, 8>");

    public override string Written => Generic;

    /// <summary>Whether this guard is the bare `List`, whose instances have elements.</summary>
    public bool OfLists => Generic == ListType.ListName;

    public override IReadOnlyList<TraitDecl> Given(IEnumerable<TraitDecl> proved, TraitRoster roster) => [.. roster.Over(Generic).Union(proved)];

    public override bool Admits(CkType at, TraitRoster roster) => Includes(at);

    /// <summary>Whether <paramref name="at"/> is an instance of the generic: a list of the bare `List`, or a data type of its declaration.</summary>
    public bool Includes(CkType at) => at is ListType ? OfLists : at is DataType data && data.Declared == Generic;

    public override bool Holds(TypeGuard narrower, IReadOnlyList<TraitDecl> given) =>
        narrower is InstancesGuard instances && instances.Generic == Generic;

    public override IReadOnlyList<TraitDecl> Lacking(CkType at, TraitRoster roster) => [];

    public override T Accept<T>(ITypeGuardVisitor<T> visitor) => visitor.VisitInstances(this);
}
