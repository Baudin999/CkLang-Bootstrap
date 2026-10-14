using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Types;

/// <summary>`Area and Sides`: traits each of which a type has, whose methods a type parameter of it has.</summary>
public sealed record GivingGuard(IReadOnlyList<HirTrait> Traits) : TypeGuard
{
    private const string And = " and ";

    public override string Written => string.Join(And, Traits.Select(trait => trait.Head.Name.Text));

    public override IReadOnlyList<HirTrait> Given(IEnumerable<HirTrait> proved, ITraitImpls roster) => [.. Traits.Union(proved)];

    public override bool Admits(CkType at, ITraitImpls roster) => !Without(Traits, at, roster).Any();

    public override bool Holds(TypeGuard narrower, IReadOnlyList<HirTrait> given) => Traits.All(given.Contains);

    public override IReadOnlyList<HirTrait> Lacking(CkType at, ITraitImpls roster) => [.. Without(Traits, at, roster).Take(1)];

    public override T Accept<T>(ITypeGuardVisitor<T> visitor) => visitor.VisitGiving(this);
}
