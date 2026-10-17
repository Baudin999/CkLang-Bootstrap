using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// A scalar stored inside a local that is no word, as an element of a list is: <see cref="Offset"/> bytes from the start
/// of <see cref="Local"/>, plus <see cref="Stride"/> bytes for each count of the word <see cref="Index"/> holds when one is
/// given. <see cref="Scalar"/> says how many bits the scalar takes and whether a read extends its sign. Every offset and
/// stride is an answer of the layout layer.
/// </summary>
public sealed record MirPlace(MirLocal Local, int Offset, MirLocal? Index, int Stride, IntegerFormat Scalar);
