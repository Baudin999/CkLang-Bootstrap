using System.Text;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Checker;

/// <summary>Reads a string literal's token as the bytes it stands for, the one place its escapes are decoded.</summary>
public static class StringLiterals
{
    private const char NewLineEscape = 'n';
    private const char TabEscape = 't';
    private const char Tab = '\t';

    private static readonly IReadOnlyDictionary<char, char> Escapes = new Dictionary<char, char>
    {
        [NewLineEscape] = Syntax.NewLine,
        [TabEscape] = Tab,
        [Syntax.Escape] = Syntax.Escape,
        [Syntax.Quote] = Syntax.Quote,
    };

    public static byte[] Bytes(Token literal, SourceText file)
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
            decoded.Append(Escapes.TryGetValue(text[at], out var escaped)
                ? escaped
                : throw new DiagnosticException(file, literal.Span, $"`\\{text[at]}` is not an escape this compiler knows",
                    "Write \\n, \\t, \\\\ or \\\" inside a string."));
        }

        return Encoding.UTF8.GetBytes(decoded.ToString());
    }
}
