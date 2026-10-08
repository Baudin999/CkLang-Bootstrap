using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>`i32 or i64`: a union of floor types, which a `match` narrows to one member.</summary>
public sealed record UnionGuard(IReadOnlyList<CkType> Members) : TypeGuard
{
    public override string Written => string.Join(Or, Members);

    public override IReadOnlyList<TraitDecl> Given(IEnumerable<TraitDecl> proved, TraitRoster roster) => [.. proved.Distinct()];

    public override bool Admits(CkType at, TraitRoster roster) => Members.Contains(at);

    public override bool Holds(TypeGuard narrower, IReadOnlyList<TraitDecl> given) =>
        narrower is UnionGuard union && union.Members.All(Members.Contains);

    public override IReadOnlyList<TraitDecl> Lacking(CkType at, TraitRoster roster) => [];

    public override T Accept<T>(ITypeGuardVisitor<T> visitor) => visitor.VisitUnion(this);
}
