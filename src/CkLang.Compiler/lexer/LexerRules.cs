namespace CkLang.Compiler.Lexer;

/// <summary>
/// The data the lexer is driven by: the structural glyphs of the grammar, and the operators Operators.ck declares, each
/// a glyph, as `+`, or a word, as `rem`. A glyph no operator declares starts no token, so deleting a declaration makes
/// its symbol a lex error; a word an operator declares is that operator wherever it stands, and never a name.
/// </summary>
public sealed class LexerRules
{
    /// <summary>The glyphs by their first character, each list longest first, so `-&gt;` wins over `-`.</summary>
    private readonly Dictionary<char, string[]> _glyphs;

    /// <summary>The words an operator is written as, as `rem`.</summary>
    private readonly HashSet<string> _words;

    public LexerRules(IEnumerable<string> punctuation, bool splitsUnknown)
    {
        var distinct = punctuation.Distinct(StringComparer.Ordinal).ToList();
        _glyphs = distinct.Where(glyph => !Word(glyph))
            .GroupBy(glyph => glyph[0])
            .ToDictionary(group => group.Key, group => group.OrderByDescending(glyph => glyph.Length).ToArray());
        _words = new HashSet<string>(distinct.Where(Word), StringComparer.Ordinal);
        SplitsUnknown = splitsUnknown;
    }

    /// <summary>Whether <paramref name="glyph"/> is a word, as `rem`, which the lexer reads as a name is read.</summary>
    private static bool Word(string glyph) => char.IsAsciiLetter(glyph[0]);

    /// <summary>Whether <paramref name="word"/>, a whole word of the source, is an operator.</summary>
    public bool IsOperator(string word) => _words.Contains(word);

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
