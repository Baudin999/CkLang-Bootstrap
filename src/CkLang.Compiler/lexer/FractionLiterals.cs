using System.Globalization;
using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Lexer;

/// <summary>
/// The fractional literal, the one place its rule is written: decimal digits, a `.`, and decimal digits, as `2.5` or
/// `0.1`, or none after the point, as `2.`, each side keeping the integer literal's rule for its digits, so
/// `1_000.000_1` is one. It writes an exact decimal number. The lexer asks it whether a number token is one and well
/// formed; the checker asks it the value the literal takes in the float format its slot gives it.
/// </summary>
public static class FractionLiterals
{
    /// <summary>The character between the whole part and the fraction.</summary>
    public const char Point = '.';

    /// <summary>
    /// Whether the number token that starts at <paramref name="start"/> of <paramref name="text"/> and ends before
    /// <paramref name="end"/>, a word of digits, goes on as a fractional literal: it is decimal, and a `.` follows it
    /// that no second `.`, letter or `_` follows. A `.` before a name is the `.` of a field or a method read on the
    /// integer, and `..` is no part of a number.
    /// </summary>
    public static bool Continues(string text, int start, int end) =>
        end < text.Length && text[end] == Point && IntegerLiterals.IsDecimal(text[start..end])
        && (end + 1 == text.Length || !(text[end + 1] == Point || char.IsAsciiLetter(text[end + 1]) || text[end + 1] == Syntax.Underscore));

    /// <summary>Why <paramref name="text"/>, a whole fractional literal, is no well-formed one, or null when it is.</summary>
    public static (string Message, string Help, string Code)? Refusal(string text)
    {
        var point = text.IndexOf(Point, StringComparison.Ordinal);
        return IntegerLiterals.Refusal(text[..point]) ?? IntegerLiterals.DecimalRefusal(text, point + 1);
    }

    /// <summary>
    /// The encoding of the value of <paramref name="format"/> nearest the exact number <paramref name="token"/> writes,
    /// a tie going to the even one, as IEEE 754 rounds a decimal into a binary format: read once, straight into the
    /// format, since rounding into binary64 first and then into binary32 can miss the nearest binary32. A number past
    /// the largest finite value of the format rounds to infinity.
    /// </summary>
    public static ulong Nearest(Token token, FloatFormat format)
    {
        var digits = token.Text.Replace(Syntax.Underscore.ToString(), string.Empty, StringComparison.Ordinal);
        return format == FloatFormat.Binary32
            ? BitConverter.SingleToUInt32Bits(float.Parse(digits, NumberStyles.AllowDecimalPoint, CultureInfo.InvariantCulture))
            : BitConverter.DoubleToUInt64Bits(double.Parse(digits, NumberStyles.AllowDecimalPoint, CultureInfo.InvariantCulture));
    }
}
