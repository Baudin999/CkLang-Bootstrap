using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser;

/// <summary>
/// Infix operators and their precedence, higher binding tighter. The numbers are those Operators.ck declares in the
/// stdlib oracle. Later the table is read from those declarations; this slice holds the two rows it needs.
/// There is no associativity: two operators of one precedence in a row do not parse.
/// </summary>
public sealed class OperatorTable(IReadOnlyDictionary<string, int> infix)
{
    /// <summary>`+` and `-` in Operators.ck.</summary>
    public const int Additive = 9;

    /// <summary>`&lt;`, `&lt;=`, `&gt;` and `&gt;=` in Operators.ck.</summary>
    public const int Comparison = 6;

    public static OperatorTable Core { get; } = new(new Dictionary<string, int>(StringComparer.Ordinal)
    {
        [Syntax.Plus] = Additive,
        [Syntax.Less] = Comparison,
    });

    public bool TryInfix(Token token, out int precedence)
    {
        precedence = 0;
        return token.Kind == TokenKind.Punctuation && infix.TryGetValue(token.Text, out precedence);
    }
}
