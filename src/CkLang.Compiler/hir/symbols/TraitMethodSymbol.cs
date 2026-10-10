using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Symbols;

/// <summary>A method a trait declares, as `add` of the trait an operator's `trait.add(a, b)` calls.</summary>
public sealed class TraitMethodSymbol(HirTrait trait, HirFn method) : Symbol
{
    public HirTrait Trait { get; } = trait;

    public HirFn Method { get; } = method;

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitTraitMethod(this);
}
