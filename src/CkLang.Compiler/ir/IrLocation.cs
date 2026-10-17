namespace CkLang.Compiler.Ir;

/// <summary>
/// Where a value stored in bytes lies: <see cref="Offset"/> bytes from the home of <see cref="Slot"/>, or from the
/// address the word <see cref="Slot"/> holds when <see cref="Indirect"/>, plus <see cref="Stride"/> bytes for each count
/// of the word <see cref="Index"/> holds when one is given.
/// </summary>
public sealed record IrLocation(IrSlot Slot, bool Indirect, int Offset, IrSlot? Index, int Stride);
