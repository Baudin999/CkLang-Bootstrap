using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Symbols;

/// <summary>
/// A method a trait declares, as `add` of the trait an operator's `trait.add(a, b)` calls, or `twice` of
/// `Double::twice(x)`. Its trait's symbol makes it once.
/// </summary>
public sealed class TraitMethodSymbol(TraitSymbol owner, HirFn method) : OwnerSymbol
{
    public TraitSymbol Owner { get; } = owner;

    public HirTrait Trait => Owner.Trait;

    public HirFn Method { get; } = method;

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitTraitMethod(this);
}
