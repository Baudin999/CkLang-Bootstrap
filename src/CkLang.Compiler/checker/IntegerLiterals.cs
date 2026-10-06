using System.Globalization;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Checker;

/// <summary>Reads a decimal integer token as a 64-bit Int, the one place that rule is written.</summary>
public static class IntegerLiterals
{
    public static bool TryRead(Token token, out long value) =>
        long.TryParse(token.Text, NumberStyles.None, CultureInfo.InvariantCulture, out value);

    /// <summary>Reads a token the checker has already accepted.</summary>
    public static long Read(Token token) =>
        TryRead(token, out var value)
            ? value
            : throw new InvalidOperationException($"the checker let through the integer `{token.Text}`");
}
