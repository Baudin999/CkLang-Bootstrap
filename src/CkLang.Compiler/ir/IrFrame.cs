namespace CkLang.Compiler.Ir;

/// <summary>The frame of one function: its bytes, and the offset of slot i from the frame's base, <c>Homes[i]</c>.</summary>
public sealed record IrFrame(int Bytes, IReadOnlyList<int> Homes);
