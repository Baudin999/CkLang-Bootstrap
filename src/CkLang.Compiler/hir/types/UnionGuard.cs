using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Types;

/// <summary>`i32 or i64`: a union of floor types, which a `match` narrows to one member.</summary>
public sealed record UnionGuard(IReadOnlyList<CkType> Members) : TypeGuard
{
    public override string Written => string.Join(Or, Members.Select(member => member.Source));

    public override IReadOnlyList<HirTrait> Given(IEnumerable<HirTrait> proved) => [.. proved.Distinct()];

    public override bool Admits(CkType at, ITraitImpls roster) => Members.Contains(at);

    public override bool Holds(TypeGuard narrower, IReadOnlyList<HirTrait> given) =>
        narrower is UnionGuard union && union.Members.All(Members.Contains);

    public override IReadOnlyList<HirTrait> Lacking(CkType at, ITraitImpls roster) => [];

    public override T Accept<T>(ITypeGuardVisitor<T> visitor) => visitor.VisitUnion(this);
}
