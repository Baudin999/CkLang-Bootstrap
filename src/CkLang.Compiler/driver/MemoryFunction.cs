namespace CkLang.Compiler.Driver;

/// <summary>
/// One function of the stack: its label, the bytes a call to it takes on the stack while it runs, its return address,
/// the registers it saves and its frame, and each function it calls, by its place in <see cref="MemoryStack.Functions"/>,
/// once.
/// </summary>
public sealed record MemoryFunction(string Label, int StackBytes, IReadOnlyList<int> Calls);
