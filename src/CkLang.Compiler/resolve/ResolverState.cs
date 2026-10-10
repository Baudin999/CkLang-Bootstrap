using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Resolve;

/// <summary>What every part of one resolution shares: the phase it writes its slots with, the names every file sees, and its refusals.</summary>
public sealed class ResolverState(HirPhase phase, Declarations declarations, Refusals refusals)
{
    public Declarations Declarations { get; } = declarations;

    public Refusals Refusals { get; } = refusals;

    /// <summary>What this resolution wrote into <paramref name="slot"/>, read back before it seals.</summary>
    public T Read<T>(Slot<T> slot) => slot.Written(phase);

    /// <summary>Writes <paramref name="symbol"/> into <paramref name="slot"/> and answers it.</summary>
    public T Write<T>(Slot<T> slot, T symbol)
    {
        slot.Write(phase, symbol);
        return symbol;
    }
}
