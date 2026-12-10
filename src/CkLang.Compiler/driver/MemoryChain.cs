using System.Globalization;

namespace CkLang.Compiler.Driver;

/// <summary>
/// The call stack of a function, as the lowering into LIR counted it: the deepest chain of calls down from a call that
/// enters it, its own frame first, each function on it once, in the order the chain first reaches it, with the frames
/// of it the chain holds at once; and <see cref="Bytes"/>, every byte those frames take on the stack.
/// </summary>
public sealed record MemoryChain(IReadOnlyList<MemoryFunction> Functions, long Bytes)
{
    /// <summary>
    /// The line `ckc memory` prints after a function's frame, its bytes, then each function of the chain in order, a
    /// function that stacks its own frames as its frame times their count:
    /// `calls     184 B   fn first 56, fn second 72 x 3, fn third 56`.
    /// </summary>
    public string Text =>
        string.Create(CultureInfo.InvariantCulture, $"calls     {Bytes} B   {string.Join(", ", Functions.Select(function => function.Text))}");
}
