using System.Globalization;

namespace CkLang.Compiler.Driver;

/// <summary>
/// One function of the stack: its label, the bytes a call to it takes on the stack while it runs, its return address,
/// the registers it saves and its frame, and how many of its frames the deepest chain holds at once, as
/// <see cref="Ir.IrChain.Frames"/> counts them: 0 for a function off it.
/// </summary>
public sealed record MemoryFunction(string Label, int StackBytes, long Frames)
{
    /// <summary>
    /// The function as a line of the stack names it, its label and the bytes a call to it takes, times its frames when
    /// it stacks more than one: `fn first 56`, `fn down 40 x 3`.
    /// </summary>
    public string Text =>
        string.Create(CultureInfo.InvariantCulture, $"{Label} {StackBytes}{(Frames == 1 ? string.Empty : $" x {Frames}")}");
}
