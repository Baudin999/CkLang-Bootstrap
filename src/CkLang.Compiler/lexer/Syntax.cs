namespace CkLang.Compiler.Lexer;

/// <summary>
/// Every structural word and glyph the core lexer and parser recognise, named once. Later these come from
/// Grammar.ckx; until then this is the one place they are spelled. Operator glyphs are not here: Operators.ck in the
/// stdlib declares them.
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

    // The words of the stdlib's declarations, which the stdlib reader reads.
    public const string Trait = "trait";
    public const string Impl = "impl";
    public const string TypeWord = "type";
    public const string Newtype = "newtype";
    public const string Data = "data";
    public const string Operator = "operator";
    public const string Effect = "effect";
    public const string Composes = "composes";
    public const string Precedence = "precedence";
    public const string Infix = "infix";

    /// <summary>The module that alone may name a machine instruction.</summary>
    public const string FloorModule = "Floor";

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

    public const string LineComment = "//";
    public const char Quote = '"';
    public const char Escape = '\\';
    public const char NewLine = '\n';
    public const char Underscore = '_';

    public static IReadOnlyList<string> Keywords { get; } = [Mod, Fn, Const, Let, Mut, While, With, Record];

    /// <summary>The words that open a top-level item. The stdlib reader steps over an item up to the next one.</summary>
    public static IReadOnlyList<string> ItemWords { get; } = [Fn, Const, Record, Trait, Impl, TypeWord, Newtype, Data, Operator, Effect];

    public static IReadOnlyList<string> Punctuation { get; } =
    [
        Arrow, OpenBrace, CloseBrace, OpenParen, CloseParen, OpenBracket, CloseBracket, Less, Greater, Semicolon,
        Colon, PathSeparator, Dot, Comma, EqualsSign,
    ];
}
