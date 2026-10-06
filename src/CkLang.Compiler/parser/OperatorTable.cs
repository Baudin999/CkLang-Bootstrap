using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser;

/// <summary>
/// The infix operators and their precedence, higher binding tighter, as Operators.ck in the stdlib declares them.
/// The compiler holds no table of its own. There is no associativity: two operators of one precedence in a row do
/// not parse.
/// </summary>
public sealed class OperatorTable(IReadOnlyDictionary<string, int> infix)
{
    public static OperatorTable Of(IEnumerable<OperatorDecl> declarations)
    {
        var infix = new Dictionary<string, int>(StringComparer.Ordinal);
        foreach (var declaration in declarations.Where(declaration => declaration.Infix))
        {
            if (!infix.TryAdd(declaration.Glyph, declaration.Precedence))
            {
                throw new DiagnosticException(declaration.File, declaration.Name.Span, null,
                    $"the infix operator `{declaration.Glyph}` is declared twice", "Declare each operator once.");
            }
        }

        return new OperatorTable(infix);
    }

    public bool TryInfix(Token token, out int precedence)
    {
        precedence = 0;
        return token.Kind == TokenKind.Punctuation && infix.TryGetValue(token.Text, out precedence);
    }
}
