using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// Whether the comparison <see cref="Operation"/> holds of two words, signed or unsigned as it says: the test a branch
/// jumps on, so no Bool is written to test again.
/// </summary>
public sealed record MirCompare(FloorOperation Operation, MirOperand Left, MirOperand Right);
