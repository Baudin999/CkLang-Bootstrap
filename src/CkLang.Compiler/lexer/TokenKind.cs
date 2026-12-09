namespace CkLang.Compiler.Lexer;

/// <summary>
/// The token classes the core lexer knows. Keywords are identifiers here: the parser reads their text, so the word
/// list can later come from Grammar.ckx without touching the lexer.
/// </summary>
public enum TokenKind
{
    Identifier,
    Integer,

    /// <summary>A fractional literal, `2.5` or `2.`: decimal digits, a `.`, and any decimal digits after it.</summary>
    Fraction,

    /// <summary>
    /// A marker glued to a decimal number's digits: a suffix after them, `%` of `12%` or `km` of `1.5km`, or a prefix
    /// before them, `$` of `$12.99` or `EUR` of `EUR23.44`, read by the one rule of <see cref="MarkedLiterals"/>, which
    /// knows no claim; the checker matches it against the claims once every file is parsed. No trivia stands between it
    /// and its number.
    /// </summary>
    Marker,
    String,

    /// <summary>A char literal, `'a'` or `'\n'`: one Unicode scalar value between single quotes.</summary>
    Char,

    /// <summary>A glyph, structural or an operator's, or a word an operator is written as, `rem`.</summary>
    Punctuation,

    /// <summary>
    /// `derive(*)`, read whole: a newtype inherits every impl of its representation. It is no word and no glyph, so no
    /// `*` of it reaches the parser, and `*` keeps its one meaning.
    /// </summary>
    DeriveAll,
    EndOfFile,
}
