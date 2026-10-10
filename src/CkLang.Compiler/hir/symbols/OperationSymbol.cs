using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Symbols;

/// <summary>An operation an effect declares, which a path through the effect calls; the config picks the function that answers it.</summary>
public sealed class OperationSymbol(HirEffect effect, HirFn operation) : Symbol
{
    public HirEffect Effect { get; } = effect;

    public HirFn Operation { get; } = operation;

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitOperation(this);
}
