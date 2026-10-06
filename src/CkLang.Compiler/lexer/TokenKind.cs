namespace CkLang.Compiler.Lexer;

/// <summary>
/// The token classes the core lexer knows. Keywords are identifiers here: the parser reads their text, so the word
/// list can later come from Grammar.ckx without touching the lexer.
/// </summary>
public enum TokenKind
{
    Identifier,
    Integer,
    String,
    Punctuation,
    EndOfFile,
}
