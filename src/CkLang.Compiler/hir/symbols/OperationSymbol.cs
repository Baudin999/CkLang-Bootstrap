using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Symbols;

/// <summary>
/// An operation an effect declares, which a path through the effect calls; the config picks the function that answers
/// it. Its effect's symbol makes it once.
/// </summary>
public sealed class OperationSymbol(EffectSymbol owner, HirFn operation) : OwnerSymbol
{
    public EffectSymbol Owner { get; } = owner;

    public HirEffect Effect => Owner.Effect;

    public HirFn Operation { get; } = operation;

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitOperation(this);
}
