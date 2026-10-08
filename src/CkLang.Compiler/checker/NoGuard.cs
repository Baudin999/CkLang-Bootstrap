using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>The guard of an unguarded type parameter, which admits every type and gives nothing.</summary>
public sealed record NoGuard : TypeGuard
{
    public override string Written => "";

    public override IReadOnlyList<TraitDecl> Given(IEnumerable<TraitDecl> proved, TraitRoster roster) => [.. proved.Distinct()];

    public override bool Admits(CkType at, TraitRoster roster) => true;

    public override bool Holds(TypeGuard narrower, IReadOnlyList<TraitDecl> given) => true;

    public override IReadOnlyList<TraitDecl> Lacking(CkType at, TraitRoster roster) => [];

    public override T Accept<T>(ITypeGuardVisitor<T> visitor) => visitor.VisitNone(this);
}
