namespace CkLang.Compiler.Hir.Nodes;

/// <summary>A trait.</summary>
public sealed class TraitSymbol(HirTrait trait) : Symbol
{
    public HirTrait Trait { get; } = trait;

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitTrait(this);
}
