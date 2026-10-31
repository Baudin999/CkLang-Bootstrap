using System.Text;
using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Lexer;

/// <summary>
/// The char literal, the one place its rule is written: exactly one Unicode scalar value between single quotes, whose
/// escapes are the string literal's. The lexer asks it whether a closed token is well formed; the checker asks it the
/// token's scalar value.
/// </summary>
public static class CharLiterals
{
    /// <summary>
    /// Why <paramref name="text"/>, a char token with its quotes, is no char literal, or null when it is one: the
    /// refusal and the range of the token it is about, relative to the token's start.
    /// </summary>
    public static (string Message, string Help, string Code, TextSpan Within)? Refusal(string text)
    {
        var body = text[1..^1];
        var scalars = 0;
        for (var at = 0; at < body.Length; scalars++)
        {
            if (body[at] != Syntax.Escape)
            {
                at += Rune.GetRuneAt(body, at).Utf16SequenceLength;
                continue;
            }

            if (!StringLiterals.TryEscape(body[at + 1], out _))
            {
                return ($"`\\{body[at + 1]}` is not an escape this compiler knows",
                    $"Write {StringLiterals.KnownEscapes} inside a char.", ErrorCodes.UnknownCharEscape, new TextSpan(at + 1, at + 3));
            }

            at += 2;
        }

        var whole = new TextSpan(0, text.Length);
        return scalars switch
        {
            0 => ("this char literal is empty", "Write one character between the quotes, as in `'a'`.", ErrorCodes.EmptyChar, whole),
            1 => null,
            _ => ($"this char literal holds {scalars} characters, and a Char is exactly one",
                "Write one Unicode scalar value, as in `'a'`; a text of several characters is a String.", ErrorCodes.ManyCharsInChar, whole),
        };
    }

    /// <summary>The Unicode scalar value a char token well formed by <see cref="Refusal"/> writes.</summary>
    public static uint Value(string text)
    {
        var body = text[1..^1];
        return body[0] == Syntax.Escape && StringLiterals.TryEscape(body[1], out var escaped)
            ? escaped
            : (uint)Rune.GetRuneAt(body, 0).Value;
    }
}
