using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// A scalar stored in bytes rather than in a word, as an element of a list is: where it lies, and how many bits it
/// takes and whether a read extends its sign.
/// </summary>
public sealed record MirPlace(MirLocation At, IntegerFormat Scalar);
