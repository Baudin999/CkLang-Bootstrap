namespace CkLang.Compiler.Mir;

/// <summary>Where a local lies in its function's frame: its offset from the frame's base and its width, the layout layer's answers.</summary>
public readonly record struct MirSlot(int Offset, int Bytes);
