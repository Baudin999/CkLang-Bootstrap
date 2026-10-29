using System.Globalization;

namespace CkLang.Compiler.Driver;

/// <summary>
/// The stack the program's functions build: every function of the program in its order, the one it starts at, the
/// deepest chain of calls from it, function by function, the bytes the entry takes before the first function runs, and
/// the most bytes a raise takes past the frame it leaves. <see cref="Bytes"/> is every byte the program takes on the stack.
/// </summary>
public sealed record MemoryStack(IReadOnlyList<MemoryFunction> Functions, int Entry, IReadOnlyList<int> Deepest, int EntryBytes, int RaiseBytes)
{
    /// <summary>What the entry takes, what each function of the deepest chain takes, and the most a raise takes past it.</summary>
    public int Bytes => EntryBytes + Deepest.Sum(index => Functions[index].StackBytes) + RaiseBytes;

    /// <summary>
    /// The line `ckc memory` prints for the stack, its total, then each part in order:
    /// `stack     255 B   entry 8, fn main 40, fn first 56, fn second 72, fn third 56, raise 23`.
    /// </summary>
    public string Text =>
        string.Create(CultureInfo.InvariantCulture,
            $"stack     {Bytes} B   entry {EntryBytes}, {string.Join(", ", Deepest.Select(index => $"{Functions[index].Label} {Functions[index].StackBytes}"))}, raise {RaiseBytes}");
}
