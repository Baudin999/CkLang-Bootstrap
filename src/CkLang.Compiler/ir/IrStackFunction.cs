namespace CkLang.Compiler.Ir;

/// <summary>
/// One function on the stack: how many of its frames are live at once, the N of its `rec&lt;N&gt;` when it calls
/// itself as a plain call and 1 for any other, and each other function it calls, by its place in the program, once.
/// </summary>
public sealed record IrStackFunction(long Frames, IReadOnlyList<int> Callees);
