using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Symbols;

/// <summary>A trait, with each method it declares.</summary>
public sealed class TraitSymbol : Symbol
{
    public TraitSymbol(HirTrait trait)
    {
        Trait = trait;
        Methods = [.. trait.Methods.Select(method => new TraitMethodSymbol(this, method))];
    }

    public HirTrait Trait { get; }

    public IReadOnlyList<TraitMethodSymbol> Methods { get; }

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitTrait(this);
}
