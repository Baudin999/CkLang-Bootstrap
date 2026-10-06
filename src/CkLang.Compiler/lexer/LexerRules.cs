namespace CkLang.Compiler.Lexer;

/// <summary>
/// The data the lexer is driven by: the structural glyphs of the grammar, and the operator glyphs Operators.ck
/// declares. A glyph no operator declares starts no token, so deleting a declaration makes its symbol a lex error.
/// </summary>
public sealed class LexerRules
{
    public LexerRules(IEnumerable<string> punctuation, bool skims)
    {
        // Longest first, so `->` wins over `-`.
        Punctuation = [.. punctuation.Distinct(StringComparer.Ordinal)
            .OrderByDescending(p => p.Length).ThenBy(p => p, StringComparer.Ordinal)];
        Skims = skims;
    }

    public IReadOnlyList<string> Punctuation { get; }

    /// <summary>
    /// Whether a character no glyph starts lexes as a token of its own. The stdlib reader skims a unit this way: it
    /// reads the declarations it needs and steps over the rest, whose glyphs the core lexer does not know.
    /// </summary>
    public bool Skims { get; }

    /// <summary>The structural glyphs alone, skimming the rest: how the stdlib units are read.</summary>
    public static LexerRules Skim { get; } = new(Syntax.Punctuation, skims: true);

    /// <summary>The structural glyphs and the operator glyphs the stdlib declares: how a program is read.</summary>
    public static LexerRules WithOperators(IEnumerable<string> glyphs) => new([.. Syntax.Punctuation, .. glyphs], skims: false);
}
