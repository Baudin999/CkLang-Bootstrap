using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>`Area or Sides`: a union of traits, at least one of which a type has, which gives none until an arm or a test proves one.</summary>
public sealed record EitherGuard(IReadOnlyList<TraitDecl> Traits) : TypeGuard
{
    public override string Written => string.Join(Or, Traits.Select(trait => trait.Name.Text));

    public override IReadOnlyList<TraitDecl> Given(IEnumerable<TraitDecl> proved, TraitRoster roster) => [.. Traits.Intersect(proved).Union(proved)];

    public override bool Admits(CkType at, TraitRoster roster) => Without(Traits, at, roster).Count() < Traits.Count;

    public override bool Holds(TypeGuard narrower, IReadOnlyList<TraitDecl> given) =>
        (narrower is EitherGuard either && either.Traits.All(Traits.Contains)) || given.Any(Traits.Contains);

    public override IReadOnlyList<TraitDecl> Lacking(CkType at, TraitRoster roster) => [.. Without(Traits, at, roster)];

    public override T Accept<T>(ITypeGuardVisitor<T> visitor) => visitor.VisitEither(this);
}
