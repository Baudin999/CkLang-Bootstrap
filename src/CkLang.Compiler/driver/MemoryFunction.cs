namespace CkLang.Compiler.Driver;

/// <summary>
/// One function of the stack: its label, the bytes a call to it takes on the stack while it runs, its return address,
/// the registers it saves and its frame, how many of its frames are live at once, the N of its `rec&lt;N&gt;` when it
/// calls itself and 1 for any other, and each other function it calls, by its place in
/// <see cref="MemoryStack.Functions"/>, once.
/// </summary>
public sealed record MemoryFunction(string Label, int StackBytes, long Frames, IReadOnlyList<int> Calls);
