using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Ir;

/// <summary>
/// A scalar stored inside a slot that is no word: <see cref="Offset"/> bytes from the slot's home, plus
/// <see cref="Stride"/> bytes for each count of the word <see cref="Index"/> holds when one is given. <see cref="Scalar"/>
/// says how many bits it takes and whether a read extends its sign.
/// </summary>
public sealed record IrPlace(IrSlot Slot, int Offset, IrSlot? Index, int Stride, IntegerFormat Scalar);
