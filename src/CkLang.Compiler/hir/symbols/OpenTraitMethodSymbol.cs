namespace CkLang.Compiler.Hir.Symbols;

/// <summary>The method of a trait call, as `twice` of `Double::twice(x)`: the impl the type of the receiver or the written type arguments choose settles it.</summary>
public sealed class OpenTraitMethodSymbol(TraitSymbol trait) : Symbol
{
    public TraitSymbol Trait { get; } = trait;

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitOpenTraitMethod(this);
}
