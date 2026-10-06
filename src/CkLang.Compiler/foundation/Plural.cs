namespace CkLang.Compiler.Foundation;

/// <summary>A count and its noun, as a message prints it: `1 op`, `2 ops`.</summary>
public static class Plural
{
    private const string Suffix = "s";

    public static string Of(int count, string noun) => count == 1 ? $"{count} {noun}" : $"{count} {noun}{Suffix}";
}
