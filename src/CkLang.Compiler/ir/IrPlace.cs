using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Ir;

/// <summary>A scalar stored in bytes rather than in a word: where it lies, how many bits it takes and whether a read extends its sign.</summary>
public sealed record IrPlace(IrLocation At, IntegerFormat Scalar);
