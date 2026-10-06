namespace CkLang.Compiler.Ir;

/// <summary>A run-time term of an address: the word in <see cref="Index"/> times <see cref="Stride"/> bytes.</summary>
public sealed record IrScale(IrSlot Index, int Stride);
