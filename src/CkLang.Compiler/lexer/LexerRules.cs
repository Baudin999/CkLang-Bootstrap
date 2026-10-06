namespace CkLang.Compiler.Lexer;

/// <summary>
/// The data the lexer is driven by: the structural glyphs of the grammar, and the operator glyphs Operators.ck
/// declares. A glyph no operator declares starts no token, so deleting a declaration makes its symbol a lex error.
/// </summary>
public sealed class LexerRules
{
    public LexerRules(IEnumerable<string> punctuation, bool splitsUnknown)
    {
        // Longest first, so `->` wins over `-`.
        Punctuation = [.. punctuation.Distinct(StringComparer.Ordinal)
            .OrderByDescending(p => p.Length).ThenBy(p => p, StringComparer.Ordinal)];
        SplitsUnknown = splitsUnknown;
    }

    public IReadOnlyList<string> Punctuation { get; }

    /// <summary>
    /// Whether a character no glyph starts lexes as a one-character token. Operators.ck is read this way, since no
    /// operator glyph exists before it declares them: a glyph such as `&lt;=` arrives as two adjacent tokens.
    /// </summary>
    public bool SplitsUnknown { get; }

    /// <summary>The structural glyphs alone: how Operators.ck is read.</summary>
    public static LexerRules Structural { get; } = new(Syntax.Punctuation, splitsUnknown: true);

    /// <summary>The structural glyphs and the operator glyphs the stdlib declares: how every other file is read.</summary>
    public static LexerRules WithOperators(IEnumerable<string> glyphs) => new([.. Syntax.Punctuation, .. glyphs], splitsUnknown: false);
}
