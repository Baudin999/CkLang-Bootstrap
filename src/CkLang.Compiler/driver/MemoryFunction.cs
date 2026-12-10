using System.Globalization;

namespace CkLang.Compiler.Driver;

/// <summary>
/// One function of a chain of calls: its label, the bytes a call to it takes on the stack while it runs, its return
/// address, the registers it saves and its frame, and how many of its frames the chain holds at once, as
/// <see cref="Ir.IrChain.Frames"/> counts them.
/// </summary>
public sealed record MemoryFunction(string Label, int StackBytes, long Frames)
{
    /// <summary>The bytes its frames take on the chain together: a call's bytes times its frames.</summary>
    public long Bytes => StackBytes * Frames;

    /// <summary>
    /// The function as a line of the stack names it, its label and the bytes a call to it takes, times its frames when
    /// it stacks more than one: `fn first 56`, `fn down 40 x 3`.
    /// </summary>
    public string Text =>
        string.Create(CultureInfo.InvariantCulture, $"{Label} {StackBytes}{(Frames == 1 ? string.Empty : $" x {Frames}")}");
}
