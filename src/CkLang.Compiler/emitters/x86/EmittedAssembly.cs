namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// The assembly of a program, and where the emitter wrote each of its functions: <paramref name="Extents"/> holds, by the
/// symbol the function was written under, its first and one past its last character in <paramref name="Text"/>.
/// </summary>
public sealed record EmittedAssembly(string Text, IReadOnlyDictionary<string, Range> Extents)
{
    /// <summary>Whether the program holds the function <paramref name="symbol"/>.</summary>
    public bool Holds(string symbol) => Extents.ContainsKey(X86Names.Quoted(symbol));

    /// <summary>The text of the function <paramref name="symbol"/>, from its `.type` line to its `.size` line; <see cref="Holds"/> says whether there is one.</summary>
    public string Of(string symbol) => Text[Extents[X86Names.Quoted(symbol)]];
}
