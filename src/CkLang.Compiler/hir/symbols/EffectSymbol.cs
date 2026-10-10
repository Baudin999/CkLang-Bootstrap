using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Symbols;

/// <summary>An effect a program declares.</summary>
public sealed class EffectSymbol(HirEffect effect) : Symbol
{
    public HirEffect Effect { get; } = effect;

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitEffect(this);
}
