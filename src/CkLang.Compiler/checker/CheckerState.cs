using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Where the checker stands as it reads: the program it settles, whose phase writes each slot, and the scopes open now.
/// </summary>
public sealed record CheckerState(CheckedProgram Program, Scopes Scopes)
{
    public HirPhase Phase => Program.Phase;

    /// <summary>Writes <paramref name="value"/> into <paramref name="slot"/> and answers it.</summary>
    public T Write<T>(Slot<T> slot, T value)
    {
        slot.Write(Phase, value);
        return value;
    }

    /// <summary>What the checker wrote into <paramref name="slot"/>.</summary>
    public T Read<T>(Slot<T> slot) => slot.Read(Phase);
}
