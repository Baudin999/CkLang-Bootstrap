using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Symbols;

/// <summary>An effect, with each operation it declares.</summary>
public sealed class EffectSymbol : Symbol
{
    public EffectSymbol(HirEffect effect)
    {
        Effect = effect;
        Operations = [.. effect.Operations.Select(operation => new OperationSymbol(this, operation))];
    }

    public HirEffect Effect { get; }

    public IReadOnlyList<OperationSymbol> Operations { get; }

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitEffect(this);
}
