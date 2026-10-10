using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Symbols;

/// <summary>A trait.</summary>
public sealed class TraitSymbol(HirTrait trait) : Symbol
{
    public HirTrait Trait { get; } = trait;

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitTrait(this);
}
