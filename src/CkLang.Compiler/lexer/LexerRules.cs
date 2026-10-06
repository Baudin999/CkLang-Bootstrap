namespace CkLang.Compiler.Lexer;

/// <summary>
/// The data the lexer is driven by. Today it is the core set this slice needs. Later the punctuation comes from the
/// operator declarations in Operators.ck and the literal claims from LiteralDSL.ck, and only this table changes.
/// </summary>
public sealed class LexerRules
{
    public LexerRules(IEnumerable<string> punctuation)
    {
        // Longest first, so `->` wins over `-`.
        Punctuation = [.. punctuation.OrderByDescending(p => p.Length).ThenBy(p => p, StringComparer.Ordinal)];
    }

    public IReadOnlyList<string> Punctuation { get; }

    public static LexerRules Core { get; } = new(Syntax.Punctuation);
}
