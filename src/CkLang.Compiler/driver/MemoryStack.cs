using System.Globalization;

namespace CkLang.Compiler.Driver;

/// <summary>
/// The stack the program's functions build, as the lowering into LIR counted it, the stack the program reserves: every
/// function of the program in its order, the deepest chain of calls from the one it starts at, function by function,
/// the bytes the entry takes before the first function runs, the most bytes a call into the crt takes past the frame it
/// is made from, a raise's, which takes the most, or a Floor leaf's syscall, and <see cref="Bytes"/>, every byte the
/// program takes on the stack. A function of the chain that lies on a call cycle takes its frames there as often as the
/// chain holds them.
/// </summary>
public sealed record MemoryStack(IReadOnlyList<MemoryFunction> Functions, IReadOnlyList<int> Deepest, int EntryBytes, int CrtBytes, long Bytes)
{
    /// <summary>
    /// The line `ckc memory` prints for the stack, its total, then each part in order, a function that stacks its own
    /// frames as its frame times their count:
    /// `stack     255 B   entry 8, fn main 40, fn first 56, fn second 72, fn third 56, crt 23`.
    /// </summary>
    public string Text =>
        string.Create(CultureInfo.InvariantCulture,
            $"stack     {Bytes} B   entry {EntryBytes}, {string.Join(", ", Deepest.Select(index => Part(Functions[index])))}, crt {CrtBytes}");

    private static string Part(MemoryFunction function) =>
        string.Create(CultureInfo.InvariantCulture, $"{function.Label} {function.StackBytes}{(function.Frames == 1 ? string.Empty : $" x {function.Frames}")}");
}
