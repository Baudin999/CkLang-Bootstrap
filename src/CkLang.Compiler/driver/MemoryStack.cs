namespace CkLang.Compiler.Driver;

/// <summary>
/// The stack the program's functions build: every function of the program in its order, the one it starts at, and the
/// deepest chain of calls from it, function by function, with the bytes its frames take together.
/// </summary>
public sealed record MemoryStack(IReadOnlyList<MemoryFunction> Functions, int Entry, IReadOnlyList<int> Deepest, int DeepestBytes);
