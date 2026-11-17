namespace CkLang.Compiler.Lexer;

/// <summary>
/// The data the lexer is driven by: the structural glyphs of the grammar, and the operator glyphs Operators.ck
/// declares. A glyph no operator declares starts no token, so deleting a declaration makes its symbol a lex error.
/// </summary>
public sealed class LexerRules
{
    /// <summary>The glyphs by their first character, each list longest first, so `-&gt;` wins over `-`.</summary>
    private readonly Dictionary<char, string[]> _glyphs;

    public LexerRules(IEnumerable<string> punctuation, bool splitsUnknown)
    {
        _glyphs = punctuation.Distinct(StringComparer.Ordinal)
            .GroupBy(glyph => glyph[0])
            .ToDictionary(group => group.Key, group => group.OrderByDescending(glyph => glyph.Length).ToArray());
        SplitsUnknown = splitsUnknown;
    }

    /// <summary>
    /// Whether a character no glyph starts lexes as a one-character token. Operators.ck is read this way, since no
    /// operator glyph exists before it declares them: a glyph such as `&lt;=` arrives as two adjacent tokens.
    /// </summary>
    public bool SplitsUnknown { get; }

    /// <summary>The structural glyphs alone: how Operators.ck is read.</summary>
    public static LexerRules Structural { get; } = new(Syntax.Punctuation, splitsUnknown: true);

    /// <summary>The structural glyphs and the operator glyphs the stdlib declares: how every other file is read.</summary>
    public static LexerRules WithOperators(IEnumerable<string> glyphs) => new([.. Syntax.Punctuation, .. glyphs], splitsUnknown: false);

    /// <summary>The longest glyph that starts at <paramref name="at"/> of <paramref name="text"/>, or null when none does.</summary>
    public string? GlyphAt(string text, int at)
    {
        if (!_glyphs.TryGetValue(text[at], out var candidates))
        {
            return null;
        }

        var rest = text.AsSpan(at);
        foreach (var glyph in candidates)
        {
            if (rest.StartsWith(glyph, StringComparison.Ordinal))
            {
                return glyph;
            }
        }

        return null;
    }
}
