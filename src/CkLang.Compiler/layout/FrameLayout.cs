namespace CkLang.Compiler.Layout;

/// <summary>
/// The frame of one function: the outgoing area at its base, <see cref="Outgoing"/> bytes, where it writes the words
/// its calls pass on the stack, then every slot it stores, each at its own offset from the frame's base for the whole
/// function, no two sharing one. Slot i lies at <c>Offsets[i]</c> and takes <c>Extents[i]</c> bytes; a passed slot lies
/// in its caller's frame and a slot in a register lives there, so the offset of either is null.
/// </summary>
public sealed record FrameLayout(int Size, int Alignment, int Outgoing, IReadOnlyList<int?> Offsets, IReadOnlyList<int> Extents) : TypeLayout(Size, Alignment);
