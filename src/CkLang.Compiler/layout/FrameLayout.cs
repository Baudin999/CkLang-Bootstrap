namespace CkLang.Compiler.Layout;

/// <summary>
/// The frame of one function: every local it stores, each its own slot at its offset from the frame's base, in the
/// order the function declares them. Slot i is <c>Slots[i]</c>.
/// </summary>
public sealed record FrameLayout(int Size, int Alignment, IReadOnlyList<PlacedSlot> Slots) : TypeLayout(Size, Alignment);
