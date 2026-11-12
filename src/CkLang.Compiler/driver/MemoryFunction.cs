namespace CkLang.Compiler.Driver;

/// <summary>
/// One function of the stack: its label, the bytes a call to it takes on the stack while it runs, its return address,
/// the registers it saves and its frame, and how many of its frames the deepest chain holds at once, as
/// <see cref="Ir.IrStack.Frames"/> counts them: 0 for a function off it.
/// </summary>
public sealed record MemoryFunction(string Label, int StackBytes, long Frames);
