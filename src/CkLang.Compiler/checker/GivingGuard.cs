using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>`Area and Sides`: traits each of which a type has, whose methods a type parameter of it has.</summary>
public sealed record GivingGuard(IReadOnlyList<TraitDecl> Traits) : TypeGuard
{
    private const string And = " and ";

    public override string Written => string.Join(And, Traits.Select(trait => trait.Name.Text));

    public override IReadOnlyList<TraitDecl> Given(IEnumerable<TraitDecl> proved, TraitRoster roster) => [.. Traits.Union(proved)];

    public override bool Admits(CkType at, TraitRoster roster) => !Without(Traits, at, roster).Any();

    public override bool Holds(TypeGuard narrower, IReadOnlyList<TraitDecl> given) => Traits.All(given.Contains);

    public override IReadOnlyList<TraitDecl> Lacking(CkType at, TraitRoster roster) => [.. Without(Traits, at, roster).Take(1)];

    public override T Accept<T>(ITypeGuardVisitor<T> visitor) => visitor.VisitGiving(this);
}
