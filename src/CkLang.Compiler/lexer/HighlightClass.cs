namespace CkLang.Compiler.Lexer;

/// <summary>
/// What a stretch of source is to a reader who colours it by its words: a keyword, a type, a number, a string or a char,
/// or a comment. Every other token is plain and gets no class.
/// </summary>
public enum HighlightClass
{
    Keyword,
    Type,
    Number,
    Text,
    Comment,
}
