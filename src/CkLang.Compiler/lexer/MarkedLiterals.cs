using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Lexer;

/// <summary>
/// The one owner of what a marked literal is, `12%`, `5km`, `$12.99` or `EUR23.44`: a body, the decimal digits it
/// writes, a fraction among them or not, a prefix glued in front of it or a suffix glued after it, or both. A literal
/// holds no space, and a glyph is a marker or a glyph of the grammar, never both, so a marked run ends at whitespace or
/// at any glyph the lexer knows, structural or an operator's, as `=`, `:`, `,`, `&gt;` or `+`. One glyph is the
/// exception: a `.` before a digit belongs to the run, as in `52°22.5'N`, and a `.` before anything else ends it, so
/// `12%.whole()` reads a method as `21.twice()` does. Anything else belongs to the run, `'` included.
/// <para>
/// A suffix is the run after the body. A prefix is either a glyph prefix, a run of characters that are no letter, digit
/// or `_`, as `$`, or a word prefix, letters and `_`, as `EUR`. A word glued to an integer body, `EUR2` or `x12`, is
/// also a name, so the lexer reads it as one, and the checker decides once every claim is known: a word a claim owns is
/// a marker and never part of a name. A word glued to a fractional body, `EUR23.44`, is no name, so the lexer reads its
/// word as a prefix. The lexer reads every run by these rules, knowing no claim, and a claim may name only a marker
/// they let through; which claim a marker names is the checker's question, asked once every file is parsed.
/// </para>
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

    /// <summary>The end of the suffix that starts at <paramref name="from"/> of <paramref name="text"/>, right after a body; <paramref name="from"/> itself where none is glued there.</summary>
    public static int SuffixEnd(string text, int from, LexerRules rules)
    {
        var at = from;
        while (at < text.Length && Continues(text, at, rules))
        {
            at++;
        }

        return at;
    }

    /// <summary>
    /// The end of the glyph prefix that starts at <paramref name="from"/> of <paramref name="text"/>, as `$` of `$12`:
    /// its run of characters a marked run holds that are no letter, digit or `_`, which a body follows glued.
    /// <paramref name="from"/> itself where no such run is there, or no body follows it.
    /// </summary>
    public static int PrefixEnd(string text, int from, LexerRules rules)
    {
        var at = from;
        while (at < text.Length && IsSymbol(text, at, rules))
        {
            at++;
        }

        if (at == from || at == text.Length || !char.IsAsciiDigit(text[at]))
        {
            return from;
        }

        return at;
    }

    /// <summary>
    /// The length of the word prefix of <paramref name="word"/>, a whole word of the source, where it is a word glued to
    /// an integer body, as 3 of `EUR23` and 1 of `x12`: its letters and `_`, which a well-formed decimal body follows to
    /// its end. 0 where the word is no such run, as `a1b` or `max`.
    /// </summary>
    public static int WordPrefix(string word)
    {
        var at = 0;
        while (at < word.Length && IsWordMarker(word[at]))
        {
            at++;
        }

        if (at == 0 || at == word.Length || !char.IsAsciiDigit(word[at]))
        {
            return 0;
        }

        if (BodyEnd(word, at) != word.Length || IntegerLiterals.Refusal(word[at..]) is not null)
        {
            return 0;
        }

        return at;
    }

    /// <summary>
    /// Why <paramref name="body"/>, the body of <paramref name="marked"/>, a number glued to a marker, is no body of a
    /// marked literal, or null where it is one: a body is decimal digits, so `$0x1F` and `0b101%` are refused.
    /// </summary>
    public static (string Message, string Help, string Code)? BodyRefusal(string marked, string body)
    {
        if (IntegerLiterals.IsDecimal(body))
        {
            return null;
        }

        return ($"`{marked}` has the body `{body}`, and a marked literal's body is written in decimal digits",
            "Write the body in decimal, as `$31` for `$0x1F`.", ErrorCodes.MarkedBodyNotDecimal);
    }

    /// <summary>The word prefix of <paramref name="name"/>, `EUR` of `EUR23`, as <see cref="WordPrefix"/> reads it; null where it has none.</summary>
    public static string? Word(string name)
    {
        var length = WordPrefix(name);
        if (length == 0)
        {
            return null;
        }

        return name[..length];
    }

    /// <summary>
    /// <paramref name="name"/>, a name that is a word glued to an integer body, as <see cref="WordPrefix"/> says, read as
    /// a marked literal: its word, a prefix, and its body, an integer, as `EUR` and `23` of `EUR23`; null for any other
    /// name.
    /// </summary>
    public static (Token Prefix, Token Body)? Read(Token name)
    {
        var length = WordPrefix(name.Text);
        if (length == 0)
        {
            return null;
        }

        var at = name.Span.Start + length;
        var prefix = new Token(TokenKind.Marker, name.LeadingTrivia, name.FullSpan.Start, name.Text[..length], new(name.Span.Start, at));
        var body = new Token(TokenKind.Integer, string.Empty, at, name.Text[length..], new(at, name.Span.End));
        return (prefix, body);
    }

    /// <summary>
    /// Whether <paramref name="marker"/> is one the lexer reads after a body, so a claim may name it as a suffix: it is
    /// not empty, it starts with no digit and no `_`, which the body takes, and the run goes on to its end.
    /// </summary>
    public static bool IsSuffix(string marker, LexerRules rules)
    {
        if (marker.Length == 0)
        {
            return false;
        }

        if (BodyEnd(marker, 0) > 0)
        {
            return false;
        }

        return SuffixEnd(marker, 0, rules) == marker.Length;
    }

    /// <summary>
    /// Whether <paramref name="marker"/> is one the lexer reads before a body, so a claim may name it as a prefix: a
    /// word of letters and `_`, as `EUR`, or a run of characters a marked run holds that are no letter, digit or `_`, as
    /// `$`.
    /// </summary>
    public static bool IsPrefix(string marker, LexerRules rules)
    {
        if (marker.Length == 0)
        {
            return false;
        }

        if (marker.All(IsWordMarker))
        {
            return true;
        }

        for (var at = 0; at < marker.Length; at++)
        {
            if (!IsSymbol(marker, at, rules))
            {
                return false;
            }
        }

        return true;
    }

    /// <summary>Whether <paramref name="c"/> belongs to a word prefix: a letter or `_`.</summary>
    private static bool IsWordMarker(char c) => char.IsAsciiLetter(c) || c == Syntax.Underscore;

    /// <summary>Whether the character at <paramref name="at"/> of <paramref name="text"/> belongs to a glyph prefix: a marked run holds it, and it is no letter, digit, `_` or `.`.</summary>
    private static bool IsSymbol(string text, int at, LexerRules rules)
    {
        var c = text[at];
        if (char.IsAsciiLetterOrDigit(c) || c == Syntax.Underscore || c == FractionLiterals.Point)
        {
            return false;
        }

        return Continues(text, at, rules);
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
