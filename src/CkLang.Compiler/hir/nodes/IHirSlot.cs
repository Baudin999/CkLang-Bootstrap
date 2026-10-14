namespace CkLang.Compiler.Hir.Nodes;

/// <summary>A <see cref="Slot{T}"/> of any type, as the phase that seals it sees it.</summary>
public interface IHirSlot
{
    /// <summary>Ends <paramref name="phase"/> for this slot when it is of the phase's pass.</summary>
    void Close(HirPhase phase);

    /// <summary>Writes the value a refused or unread tree holds, when this slot is of the phase's pass and unwritten.</summary>
    void Abandon(HirPhase phase);
}
