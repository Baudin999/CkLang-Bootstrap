using System.Text;
using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Lexer;

/// <summary>
/// The char literal, the one place its rule is written: exactly one Unicode scalar value between single quotes, whose
/// escapes are the string literal's, read by <see cref="Escapes"/>. The lexer asks it for the scalar value of a decoded
/// body; the token keeps that value.
/// </summary>
public static class CharLiterals
{
    /// <summary>The scalar value of <paramref name="decoded"/>, a char literal's body once its escapes are read, or why it is none.</summary>
    public static (uint? Value, (string Message, string Help, string Code)? Refusal) Read(string decoded)
    {
        var scalars = decoded.EnumerateRunes().Count();
        return scalars switch
        {
            0 => (null, ("this char literal is empty", "Write one character between the quotes, as in `'a'`.", ErrorCodes.EmptyChar)),
            1 => ((uint)Rune.GetRuneAt(decoded, 0).Value, null),
            _ => (null, ($"this char literal holds {scalars} characters, and a Char is exactly one",
                "Write one Unicode scalar value, as in `'a'`; a text of several characters is a String.", ErrorCodes.ManyCharsInChar)),
        };
    }
}
