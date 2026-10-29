namespace CkLang.Compiler.Layout;

/// <summary>
/// The frame of one function: every slot it stores, each at its own offset from the frame's base for the whole
/// function, no two sharing one. Slot i lies at <c>Offsets[i]</c>.
/// </summary>
public sealed record FrameLayout(int Size, int Alignment, IReadOnlyList<int> Offsets) : TypeLayout(Size, Alignment);
