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
    String,

    /// <summary>A char literal, `'a'` or `'\n'`: one Unicode scalar value between single quotes.</summary>
    Char,
    Punctuation,
    EndOfFile,
}
