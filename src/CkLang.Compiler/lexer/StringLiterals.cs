using System.Text;
using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Lexer;

/// <summary>
/// Reads a string literal's token as the bytes it stands for. Its escapes are the one table a char literal reads too,
/// so a `\n` is the same character in both.
/// </summary>
public static class StringLiterals
{
    /// <summary>The escapes a literal may write, as a help spells them.</summary>
    public const string KnownEscapes = "\\n, \\t, \\0, \\\\, \\' or \\\"";

    private const char NewLineEscape = 'n';
    private const char TabEscape = 't';
    private const char NulEscape = '0';
    private const char Tab = '\t';
    private const char Nul = '\0';

    private static readonly IReadOnlyDictionary<char, char> Escapes = new Dictionary<char, char>
    {
        [NewLineEscape] = Syntax.NewLine,
        [TabEscape] = Tab,
        [NulEscape] = Nul,
        [Syntax.Escape] = Syntax.Escape,
        [Syntax.Quote] = Syntax.Quote,
        [Syntax.Apostrophe] = Syntax.Apostrophe,
    };

    /// <summary>The character the escape `\<paramref name="escape"/>` names; false when it names none.</summary>
    public static bool TryEscape(char escape, out char decoded) => Escapes.TryGetValue(escape, out decoded);

    /// <summary>The bytes <paramref name="literal"/> of <paramref name="file"/> stands for; an unknown escape is reported into <paramref name="sink"/> and stops.</summary>
    public static byte[] Bytes(Token literal, SourceText file, ErrorSink sink)
    {
        var text = literal.Text[1..^1];
        var decoded = new StringBuilder();
        for (var at = 0; at < text.Length; at++)
        {
            if (text[at] != Syntax.Escape)
            {
                decoded.Append(text[at]);
                continue;
            }

            at++;
            decoded.Append(TryEscape(text[at], out var escaped)
                ? escaped
                : throw sink.Refuse(file.Place(literal.Span), $"`\\{text[at]}` is not an escape this compiler knows",
                    $"Write {KnownEscapes} inside a string."));
        }

        return Encoding.UTF8.GetBytes(decoded.ToString());
    }
}
