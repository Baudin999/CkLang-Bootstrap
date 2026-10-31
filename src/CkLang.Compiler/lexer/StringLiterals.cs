using System.Text;

namespace CkLang.Compiler.Lexer;

/// <summary>The bytes a string literal stands for.</summary>
public static class StringLiterals
{
    /// <summary>The UTF-8 bytes of <paramref name="literal"/>, a string token whose escapes the lexer read.</summary>
    public static byte[] Bytes(Token literal) => Encoding.UTF8.GetBytes(literal.Decoded!);
}
