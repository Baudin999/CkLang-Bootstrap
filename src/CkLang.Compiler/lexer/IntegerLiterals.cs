using System.Globalization;

namespace CkLang.Compiler.Lexer;

/// <summary>Reads a decimal integer token as a number, the one place that rule is written.</summary>
public static class IntegerLiterals
{
    public static bool TryRead(Token token, out long value) =>
        long.TryParse(token.Text, NumberStyles.None, CultureInfo.InvariantCulture, out value);

    /// <summary>A size: a capacity or a width in bits, a number from 1 up.</summary>
    public static bool TryReadSize(Token token, out int size) =>
        int.TryParse(token.Text, NumberStyles.None, CultureInfo.InvariantCulture, out size) && size > 0;

    /// <summary>Reads a token the checker has already accepted.</summary>
    public static long Read(Token token) =>
        TryRead(token, out var value)
            ? value
            : throw new InvalidOperationException($"the checker let through the integer `{token.Text}`");
}
