using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Types;

/// <summary>The guard of an unguarded type parameter, which admits every type and gives nothing.</summary>
public sealed record NoGuard : TypeGuard
{
    public override string Written => "";

    public override IReadOnlyList<HirTrait> Given(IEnumerable<HirTrait> proved, ITraitImpls roster) => [.. proved.Distinct()];

    public override bool Admits(CkType at, ITraitImpls roster) => true;

    public override bool Holds(TypeGuard narrower, IReadOnlyList<HirTrait> given) => true;

    public override IReadOnlyList<HirTrait> Lacking(CkType at, ITraitImpls roster) => [];

    public override T Accept<T>(ITypeGuardVisitor<T> visitor) => visitor.VisitNone(this);
}
