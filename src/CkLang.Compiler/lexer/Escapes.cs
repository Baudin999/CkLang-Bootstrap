using System.Text;
using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Lexer;

/// <summary>
/// The one reader of escapes, for a string literal and a char literal alike: it walks a literal's body once, decodes
/// each escape and finds the first that names no character. The lexer calls it and the token keeps the result, so
/// nothing downstream reads an escape again.
/// </summary>
public static class Escapes
{
    /// <summary>The escapes a literal may write, as a help spells them.</summary>
    public const string Known = "\\n, \\t, \\0, \\\\, \\' or \\\"";

    private const char NewLineEscape = 'n';
    private const char TabEscape = 't';
    private const char NulEscape = '0';
    private const char Tab = '\t';
    private const char Nul = '\0';

    private static readonly IReadOnlyDictionary<char, char> Table = new Dictionary<char, char>
    {
        [NewLineEscape] = Syntax.NewLine,
        [TabEscape] = Tab,
        [NulEscape] = Nul,
        [Syntax.Escape] = Syntax.Escape,
        [Syntax.Quote] = Syntax.Quote,
        [Syntax.Apostrophe] = Syntax.Apostrophe,
    };

    /// <summary>
    /// What <paramref name="body"/>, a literal's text between its quotes, stands for, with each escape replaced by the
    /// character it names; or, in <c>Unknown</c>, the range of the first escape that names none, relative to
    /// <paramref name="body"/>.
    /// </summary>
    public static (string Text, TextSpan? Unknown) Decode(string body)
    {
        var decoded = new StringBuilder();
        for (var at = 0; at < body.Length; at++)
        {
            if (body[at] != Syntax.Escape)
            {
                decoded.Append(body[at]);
            }
            else if (Table.TryGetValue(body[++at], out var escaped))
            {
                decoded.Append(escaped);
            }
            else
            {
                return (decoded.ToString(), new TextSpan(at - 1, at + 1));
            }
        }

        return (decoded.ToString(), null);
    }
}
