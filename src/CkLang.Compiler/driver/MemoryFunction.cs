namespace CkLang.Compiler.Driver;

/// <summary>One function of the stack: its label, the bytes of its frame, and each function it calls, by its place in <see cref="MemoryStack.Functions"/>, once.</summary>
public sealed record MemoryFunction(string Label, int FrameSize, IReadOnlyList<int> Calls);
