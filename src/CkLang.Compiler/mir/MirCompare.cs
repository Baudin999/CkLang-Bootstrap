using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// Whether the comparison <see cref="Operation"/> holds of two words, signed or unsigned as it says: the test a branch
/// jumps on, so no Bool is written to test again. <see cref="Said"/> is where the source writes the test, or null for a
/// test the compiler makes of its own, as a match arm's.
/// </summary>
public sealed record MirCompare(FloorOperation Operation, MirOperand Left, MirOperand Right, MirSource? Said);
