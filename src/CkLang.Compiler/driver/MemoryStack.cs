using CkLang.Compiler.Foundation;
using System.Globalization;

namespace CkLang.Compiler.Driver;

/// <summary>
/// The stack the program's functions build: every function of the program in its order, the one it starts at, and the
/// deepest chain of calls from it, function by function, with the bytes its frames take together.
/// </summary>
public sealed record MemoryStack(IReadOnlyList<MemoryFunction> Functions, int Entry, IReadOnlyList<int> Deepest, int DeepestBytes)
{
    /// <summary>The line `ckc memory` prints for the stack: `stack     96 B over 4 frames: fn main > fn first > fn second > fn third`.</summary>
    public string Text =>
        string.Create(CultureInfo.InvariantCulture,
            $"stack     {DeepestBytes} B over {Plural.Of(Deepest.Count, "frame")}: {string.Join(" > ", Deepest.Select(index => Functions[index].Label))}");
}
