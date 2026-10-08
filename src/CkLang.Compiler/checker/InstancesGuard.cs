using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// `List`, bare: every instance of the generic List, which gives what every instance has, its elements to iterate, and
/// which a `match` narrows to one instance.
/// </summary>
public sealed record InstancesGuard : TypeGuard
{
    public override string Written => ListType.ListName;

    public override IReadOnlyList<TraitDecl> Given(IEnumerable<TraitDecl> proved) => [];

    public override bool Admits(CkType at, TraitRoster roster) => at is ListType;

    public override bool Holds(TypeGuard narrower, IReadOnlyList<TraitDecl> given) => narrower is InstancesGuard;

    public override IReadOnlyList<TraitDecl> Lacking(CkType at, TraitRoster roster) => [];

    public override T Accept<T>(ITypeGuardVisitor<T> visitor) => visitor.VisitInstances(this);
}
