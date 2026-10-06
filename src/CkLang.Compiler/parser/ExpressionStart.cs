using CkLang.Compiler.Lexer;
using static CkLang.Compiler.Lexer.Syntax;

namespace CkLang.Compiler.Parser;

/// <summary>Which tokens can open an expression, the one-token test behind the `::` target rule.</summary>
public static class ExpressionStart
{
    public static bool Begins(Token token) =>
        token.Kind is TokenKind.Integer or TokenKind.String
        || TokenCursor.IsName(token)
        || token.Is(OpenParen)
        || token.Is(OpenBracket);
}
