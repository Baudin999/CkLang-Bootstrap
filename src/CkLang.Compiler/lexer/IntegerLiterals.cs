using System.Globalization;

namespace CkLang.Compiler.Lexer;

/// <summary>
/// Reads a decimal integer token as a number, the one place that rule is written. Whether a type holds the number is
/// the checker's question, asked of the stdlib's types.
/// </summary>
public static class IntegerLiterals
{
    public static bool TryRead(Token token, out Int128 value) =>
        Int128.TryParse(token.Text, NumberStyles.None, CultureInfo.InvariantCulture, out value);

    /// <summary>A size: a capacity or a width in bits, a number from 1 up.</summary>
    public static bool TryReadSize(Token token, out int size) =>
        int.TryParse(token.Text, NumberStyles.None, CultureInfo.InvariantCulture, out size) && size > 0;
}
