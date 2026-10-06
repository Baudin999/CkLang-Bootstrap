using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Parser;

/// <summary>
/// The infix operators and their precedence, higher binding tighter, as Operators.ck in the stdlib declares them.
/// The compiler holds no table of its own. There is no associativity: two operators of one precedence in a row do
/// not parse.
/// </summary>
public sealed class OperatorTable(IReadOnlyDictionary<string, int> infix)
{
    /// <summary>No operator at all: how Operators.ck itself is read, before it has declared any.</summary>
    public static OperatorTable None { get; } = new(new Dictionary<string, int>());

    public static OperatorTable Of(IEnumerable<OperatorDecl> declarations)
    {
        var infix = new Dictionary<string, int>(StringComparer.Ordinal);
        foreach (var declaration in declarations)
        {
            var precedence = Precedence(declaration);
            if (declaration.Infix && !infix.TryAdd(declaration.Glyph, precedence))
            {
                throw new DiagnosticException(declaration.File, declaration.GlyphTokens[0].Span, null,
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

    private static int Precedence(OperatorDecl declaration) =>
        declaration.Precedence is { } token && IntegerLiterals.TryRead(token, out var value) && value <= int.MaxValue
            ? (int)value
            : throw new DiagnosticException(declaration.File, (declaration.Precedence ?? declaration.GlyphTokens[0]).Span, null,
                $"the operator `{declaration.Glyph}` declares no precedence", "Declare one, as in `precedence: 9,`.");
}
