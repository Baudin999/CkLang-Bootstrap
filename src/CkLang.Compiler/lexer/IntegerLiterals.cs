using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Lexer;

/// <summary>
/// The integer literal, the one place its rule is written: decimal `1_000`, hex `0xFF` and binary `0b1010`, a `_`
/// only between two digits. The lexer asks it whether a number token is well formed; the checker asks it the
/// token's value. Whether a type holds the number is the checker's question, asked of the stdlib's types.
/// </summary>
public static class IntegerLiterals
{
    private const int Decimal = 10;
    private const int Hex = 16;
    private const int Binary = 2;
    private const string HexPrefix = "0x";
    private const string BinaryPrefix = "0b";
    private const char Zero = '0';
    private const char LowestLetterDigit = 'a';

    /// <summary>
    /// Why <paramref name="text"/>, the whole word a number token starts, is no integer literal, or null when it is
    /// one. The word runs over every letter, digit and `_` after the first digit, so `123abc` is one refused token.
    /// </summary>
    public static (string Message, string Help, string Code)? Refusal(string text)
    {
        var (radix, from) = Base(text);
        if (from == text.Length)
        {
            return ($"`{text}` has no digits after its prefix",
                "Write at least one digit after `0x` or `0b`, as in `0x0` or `0b0`.", ErrorCodes.MalformedNumber);
        }

        return Refusal(text, from, radix);
    }

    /// <summary>
    /// Why the characters of <paramref name="text"/> from <paramref name="from"/> to its end are no decimal digits, or
    /// null when they are, by the rule an integer literal's digits keep: the fraction of a fractional literal, `2.5`.
    /// </summary>
    public static (string Message, string Help, string Code)? DecimalRefusal(string text, int from) => Refusal(text, from, Decimal);

    /// <summary>
    /// Why the characters of <paramref name="text"/> from <paramref name="from"/> to its end are no digits of
    /// <paramref name="radix"/>, or null when they are: each a digit, and a `_` only between two of them.
    /// </summary>
    private static (string Message, string Help, string Code)? Refusal(string text, int from, int radix)
    {
        for (var at = from; at < text.Length; at++)
        {
            var c = text[at];
            if (c == Syntax.Underscore)
            {
                var between = at > from && at + 1 < text.Length
                    && Digit(text[at - 1], radix) is not null && Digit(text[at + 1], radix) is not null;
                if (!between)
                {
                    return ($"`{text}` has a `_` that does not stand between two digits",
                        "Write `_` only between two digits, as in `1_000` or `0xFF_FF`.", ErrorCodes.MalformedNumber);
                }
            }
            else if (Digit(c, radix) is null)
            {
                return radix == Decimal
                    ? ($"the number `{text}` runs straight into `{text[at..]}`",
                        "Put a space or an operator between a number and a name. A number takes no suffix; write hex as `0xFF` and binary as `0b1010`.",
                        ErrorCodes.NumberRunsIntoName)
                    : ($"`{text}` holds `{c}`, which is no {(radix == Hex ? "hex" : "binary")} digit",
                        "A hex literal takes 0-9, a-f and A-F after `0x`; a binary literal takes 0 and 1 after `0b`.",
                        ErrorCodes.MalformedNumber);
            }
        }

        return null;
    }

    /// <summary>The exact number <paramref name="token"/> writes, or false when it is past what an Int128 holds.</summary>
    public static bool TryRead(Token token, out Int128 value)
    {
        var (radix, from) = Base(token.Text);
        value = 0;
        foreach (var c in token.Text.AsSpan(from))
        {
            if (Digit(c, radix) is not { } digit)
            {
                continue;
            }

            if (value > (Int128.MaxValue - digit) / radix)
            {
                return false;
            }

            value = value * radix + digit;
        }

        return true;
    }

    /// <summary>A width in bits, as a Floor leaf declares it: a number from 1 up.</summary>
    public static bool TryReadWidth(Token token, out int width)
    {
        var read = TryRead(token, out var value) && value > 0 && value <= int.MaxValue;
        width = read ? (int)value : 0;
        return read;
    }

    /// <summary>Whether <paramref name="text"/>, a number token, is written in decimal: it has no `0x` or `0b` prefix.</summary>
    public static bool IsDecimal(string text) => Base(text).Radix == Decimal;

    /// <summary>The radix of <paramref name="text"/> and where its digits start, after a lowercase `0x` or `0b`.</summary>
    private static (int Radix, int From) Base(string text)
    {
        if (text.StartsWith(HexPrefix, StringComparison.Ordinal))
        {
            return (Hex, HexPrefix.Length);
        }

        return text.StartsWith(BinaryPrefix, StringComparison.Ordinal) ? (Binary, BinaryPrefix.Length) : (Decimal, 0);
    }

    /// <summary>The value of <paramref name="c"/> as a digit of <paramref name="radix"/>, or null when it is none.</summary>
    private static int? Digit(char c, int radix)
    {
        var digit = char.IsAsciiDigit(c) ? c - Zero
            : char.IsAsciiHexDigit(c) ? char.ToLowerInvariant(c) - LowestLetterDigit + Decimal
            : radix;
        return digit < radix ? digit : null;
    }
}
