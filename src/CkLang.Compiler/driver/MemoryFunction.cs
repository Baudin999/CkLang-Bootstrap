namespace CkLang.Compiler.Driver;

/// <summary>
/// One function of the stack: its label, the bytes a call to it takes on the stack while it runs, its return address,
/// the registers it saves and its frame, and how many of its frames are live at once in one chain, the N of its
/// `rec&lt;N&gt;` when it lies on a call cycle and 1 for any other.
/// </summary>
public sealed record MemoryFunction(string Label, int StackBytes, long Frames);
