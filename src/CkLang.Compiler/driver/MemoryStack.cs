using System.Globalization;

namespace CkLang.Compiler.Driver;

/// <summary>
/// The stack the program's functions build: every function of the program in its order, the one it starts at, the
/// deepest chain of calls from it, function by function, the bytes the entry takes before the first function runs, and
/// the most bytes a raise takes past the frame it leaves. A function of the chain that calls itself takes its frames
/// there as often as its `rec&lt;N&gt;` lets them stack. <see cref="Bytes"/> is every byte the program takes on the stack.
/// </summary>
public sealed record MemoryStack(IReadOnlyList<MemoryFunction> Functions, int Entry, IReadOnlyList<int> Deepest, int EntryBytes, int RaiseBytes)
{
    /// <summary>
    /// What the entry takes, what each function of the deepest chain takes, and the most a raise takes past it. N frames
    /// of a `rec&lt;N&gt;` up to the largest Int, each of fewer bytes than an int counts, sum far inside an Int128, so the
    /// account never wraps.
    /// </summary>
    public Int128 Bytes => Deepest.Aggregate((Int128)EntryBytes + RaiseBytes, (sum, index) => sum + ((Int128)Functions[index].Frames * Functions[index].StackBytes));

    /// <summary>
    /// The line `ckc memory` prints for the stack, its total, then each part in order, a function that stacks its own
    /// frames as its frame times their count:
    /// `stack     255 B   entry 8, fn main 40, fn first 56, fn second 72, fn third 56, raise 23`.
    /// </summary>
    public string Text =>
        string.Create(CultureInfo.InvariantCulture,
            $"stack     {Bytes} B   entry {EntryBytes}, {string.Join(", ", Deepest.Select(index => Part(Functions[index])))}, raise {RaiseBytes}");

    private static string Part(MemoryFunction function) =>
        string.Create(CultureInfo.InvariantCulture, $"{function.Label} {function.StackBytes}{(function.Frames == 1 ? string.Empty : $" x {function.Frames}")}");
}
