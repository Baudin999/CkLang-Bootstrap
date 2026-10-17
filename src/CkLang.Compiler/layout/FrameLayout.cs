namespace CkLang.Compiler.Layout;

/// <summary>
/// The frame of one function: every local it stores, each its own slot at its offset from the frame's base for the
/// whole function, no two sharing one. Slot i is <c>Slots[i]</c>, local i of the function.
/// </summary>
public sealed record FrameLayout(int Size, int Alignment, IReadOnlyList<PlacedSlot> Slots) : TypeLayout(Size, Alignment);
