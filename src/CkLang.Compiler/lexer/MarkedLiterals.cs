namespace CkLang.Compiler.Lexer;

/// <summary>
/// The one owner of what a marked literal is, `12%` or `5km`: a body, the decimal digits it writes, and a marker glued
/// after it. A glyph is a marker or a glyph of the grammar, never both, so a marked run ends at whitespace or at any glyph
/// the lexer knows, structural or an operator's, as `=`, `:`, `,`, `&gt;` or `+`. One glyph is the exception: a `.`
/// before a digit belongs to the run, as in `52°22.5'N`, and a `.` before anything else ends it, so `12%.whole()` reads a
/// method as `21.twice()` does. Anything else belongs to the run, `'` included. The lexer reads the run by this rule,
/// knowing no claim, and a claim may name only a marker this rule lets through; which claim a marker names is the
/// checker's question, asked once every file is parsed.
/// </summary>
public static class MarkedLiterals
{
    /// <summary>The end of the body that starts at <paramref name="from"/> of <paramref name="text"/>: its decimal digits and the `_` between them.</summary>
    public static int BodyEnd(string text, int from)
    {
        var at = from;
        while (at < text.Length && (char.IsAsciiDigit(text[at]) || text[at] == Syntax.Underscore))
        {
            at++;
        }

        return at;
    }

    /// <summary>The end of the marker that starts at <paramref name="from"/> of <paramref name="text"/>, right after a body; <paramref name="from"/> itself where none is glued there.</summary>
    public static int MarkerEnd(string text, int from, LexerRules rules)
    {
        var at = from;
        while (at < text.Length && Continues(text, at, rules))
        {
            at++;
        }

        return at;
    }

    /// <summary>
    /// Whether <paramref name="marker"/> is one the lexer reads after a body, so a claim may name it: it is not empty,
    /// it starts with no digit and no `_`, which the body takes, and the run goes on to its end.
    /// </summary>
    public static bool IsMarker(string marker, LexerRules rules)
    {
        if (marker.Length == 0)
        {
            return false;
        }

        if (BodyEnd(marker, 0) > 0)
        {
            return false;
        }

        return MarkerEnd(marker, 0, rules) == marker.Length;
    }

    /// <summary>
    /// Whether the character at <paramref name="at"/> of <paramref name="text"/> belongs to a marked run: it is no
    /// whitespace, and starts no glyph <paramref name="rules"/> know but a `.` before a digit.
    /// </summary>
    private static bool Continues(string text, int at, LexerRules rules)
    {
        if (char.IsWhiteSpace(text[at]))
        {
            return false;
        }

        if (text[at] == FractionLiterals.Point)
        {
            return at + 1 < text.Length && char.IsAsciiDigit(text[at + 1]);
        }

        return rules.GlyphAt(text, at) is null;
    }
}
