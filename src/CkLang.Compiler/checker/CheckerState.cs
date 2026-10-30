using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Where the checker stands as it reads: the program it settles, whose phase writes each slot, the scopes open now,
/// and the sink it reports each refusal into.
/// </summary>
public sealed record CheckerState(CheckedProgram Program, Scopes Scopes, ErrorSink Sink)
{
    public HirPhase Phase => Program.Phase;

    /// <summary>What the compiler knows where the checker reads now: in dead code a raise is no refusal.</summary>
    public KnownValues Known => Scopes.Live ? Program.Known : Program.Known.Dead;

    /// <summary>Writes <paramref name="value"/> into <paramref name="slot"/> and answers it.</summary>
    public T Write<T>(Slot<T> slot, T value)
    {
        slot.Write(Phase, value);
        return value;
    }

    /// <summary>What the checker wrote into <paramref name="slot"/>.</summary>
    public T Read<T>(Slot<T> slot) => slot.Read(Phase);
}
