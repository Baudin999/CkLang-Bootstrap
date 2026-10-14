using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Types;

/// <summary>`Area or Sides`: a union of traits, at least one of which a type has, which gives none until an arm or a test proves one.</summary>
public sealed record EitherGuard(IReadOnlyList<HirTrait> Traits) : TypeGuard
{
    public override string Written => string.Join(Or, Traits.Select(trait => trait.Head.Name.Text));

    public override IReadOnlyList<HirTrait> Given(IEnumerable<HirTrait> proved, ITraitImpls roster) => [.. Traits.Intersect(proved).Union(proved)];

    public override bool Admits(CkType at, ITraitImpls roster) => Without(Traits, at, roster).Count() < Traits.Count;

    public override bool Holds(TypeGuard narrower, IReadOnlyList<HirTrait> given) =>
        (narrower is EitherGuard either && either.Traits.All(Traits.Contains)) || given.Any(Traits.Contains);

    public override IReadOnlyList<HirTrait> Lacking(CkType at, ITraitImpls roster) => [.. Without(Traits, at, roster)];

    public override T Accept<T>(ITypeGuardVisitor<T> visitor) => visitor.VisitEither(this);
}
