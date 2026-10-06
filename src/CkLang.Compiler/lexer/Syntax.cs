namespace CkLang.Compiler.Lexer;

/// <summary>
/// Every word and glyph the core lexer and parser recognise, named once. Later these come from Grammar.ckx and the
/// operator declarations; until then this is the one place they are spelled.
/// </summary>
public static class Syntax
{
    public const string Mod = "mod";
    public const string Fn = "fn";
    public const string Const = "const";
    public const string Let = "let";
    public const string Mut = "mut";
    public const string While = "while";
    public const string With = "with";
    public const string Record = "record";

    public const string Arrow = "->";
    public const string OpenBrace = "{";
    public const string CloseBrace = "}";
    public const string OpenParen = "(";
    public const string CloseParen = ")";
    public const string OpenBracket = "[";
    public const string CloseBracket = "]";
    public const string Less = "<";
    public const string Greater = ">";
    public const string Semicolon = ";";
    public const string Colon = ":";
    public const string PathSeparator = "::";
    public const string Dot = ".";
    public const string Comma = ",";
    public const string EqualsSign = "=";
    public const string Plus = "+";

    public const string LineComment = "//";
    public const char Quote = '"';
    public const char Escape = '\\';
    public const char NewLine = '\n';
    public const char Underscore = '_';

    public static IReadOnlyList<string> Keywords { get; } = [Mod, Fn, Const, Let, Mut, While, With, Record];

    public static IReadOnlyList<string> Punctuation { get; } =
    [
        Arrow, OpenBrace, CloseBrace, OpenParen, CloseParen, OpenBracket, CloseBracket, Less, Greater, Semicolon,
        Colon, PathSeparator, Dot, Comma, EqualsSign, Plus,
    ];
}
