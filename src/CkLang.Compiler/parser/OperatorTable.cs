using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Parser;

/// <summary>
/// The one map from an infix glyph to its declaration in Operators.ck and its precedence, higher binding tighter. The
/// parser climbs by the precedence; the checker resolves an application through the declaration. The compiler holds
/// no table of its own. There is no associativity: two operators of one precedence in a row do not parse.
/// </summary>
public sealed class OperatorTable(IReadOnlyDictionary<string, (OperatorDecl Declaration, int Precedence)> infix)
{
    /// <summary>No operator at all: how Operators.ck itself is read, before it has declared any.</summary>
    public static OperatorTable None { get; } = new(new Dictionary<string, (OperatorDecl, int)>());

    /// <summary>Every infix declaration, each glyph once.</summary>
    public IEnumerable<OperatorDecl> Infix => infix.Values.Select(entry => entry.Declaration);

    public static OperatorTable Of(IEnumerable<OperatorDecl> declarations)
    {
        var infix = new Dictionary<string, (OperatorDecl, int)>(StringComparer.Ordinal);
        foreach (var declaration in declarations)
        {
            var precedence = Precedence(declaration);
            if (declaration.Infix && !infix.TryAdd(declaration.Glyph, (declaration, precedence)))
            {
                throw new DiagnosticException(declaration.File, declaration.GlyphTokens[0].Span, null,
                    $"the infix operator `{declaration.Glyph}` is declared twice", "Declare each operator once.");
            }
        }

        return new OperatorTable(infix);
    }

    public bool TryInfix(Token token, out int precedence)
    {
        var found = infix.TryGetValue(token.Text, out var entry) && token.Kind == TokenKind.Punctuation;
        precedence = entry.Precedence;
        return found;
    }

    /// <summary>The declaration of the infix glyph a parsed application carries.</summary>
    public OperatorDecl Declaration(string glyph) =>
        infix.TryGetValue(glyph, out var entry)
            ? entry.Declaration
            : throw new InvalidOperationException($"the parser let through the undeclared operator `{glyph}`");

    private static int Precedence(OperatorDecl declaration)
    {
        if (declaration.Precedence is not { } token || !IntegerLiterals.TryRead(token, out var value))
        {
            throw new DiagnosticException(declaration.File, (declaration.Precedence ?? declaration.GlyphTokens[0]).Span, null,
                $"the operator `{declaration.Glyph}` declares no precedence", "Declare one, as in `precedence: 9,`.");
        }

        return value <= int.MaxValue
            ? (int)value
            : throw new DiagnosticException(declaration.File, token.Span, null,
                $"the precedence {token.Text} of the operator `{declaration.Glyph}` is above the most this compiler holds, {int.MaxValue}",
                "Declare a smaller precedence; only the order between operators matters.");
    }
}
