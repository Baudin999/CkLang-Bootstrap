using CkLang.Compiler.Emitters.X86;

namespace CkLang.Compiler.Driver;

/// <summary>
/// One function's lines of a program's assembly, cut from the text the emitter wrote: the emitter marks each function
/// with a `.type` line before it and a `.size` line after it, and nothing else is written between them.
/// </summary>
public static class FunctionAssembly
{
    private const char LineEnd = '\n';

    /// <summary>The lines of <paramref name="assembly"/> from the `.type` line of <paramref name="symbol"/> to its `.size` line, each ended by a newline.</summary>
    public static string Of(string assembly, string symbol)
    {
        var quoted = X86Names.Quoted(symbol);
        var lines = assembly.Split(LineEnd);
        var first = Array.FindIndex(lines, line => line.StartsWith($"\t.type {quoted},", StringComparison.Ordinal));
        var last = Array.FindIndex(lines, first, line => line.StartsWith($"\t.size {quoted},", StringComparison.Ordinal));
        return string.Concat(lines[first..(last + 1)].Select(line => $"{line}{LineEnd}"));
    }
}
