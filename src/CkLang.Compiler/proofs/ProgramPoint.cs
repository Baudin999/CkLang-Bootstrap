namespace CkLang.Compiler.Proofs;

/// <summary>
/// A point of a function's code: the statement at <see cref="Index"/> of block <see cref="Block"/>, or its terminator
/// when the index is the count of its statements.
/// </summary>
public readonly record struct ProgramPoint(int Block, int Index);
