using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Symbols;

/// <summary>A trait, with each field and each method it declares.</summary>
public sealed class TraitSymbol : Symbol
{
    public TraitSymbol(HirTrait trait)
    {
        Trait = trait;
        Fields = [.. trait.Fields.Select(field => new TraitFieldSymbol(this, field))];
        Methods = [.. trait.Methods.Select(method => new TraitMethodSymbol(this, method))];
    }

    public HirTrait Trait { get; }

    public IReadOnlyList<TraitFieldSymbol> Fields { get; }

    public IReadOnlyList<TraitMethodSymbol> Methods { get; }

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitTrait(this);
}
