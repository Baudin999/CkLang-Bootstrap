using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Parser;

/// <summary>
/// The one map from a glyph and its fixity to its declaration in Operators.ck and its precedence, higher binding
/// tighter. One glyph may be declared once infix and once prefix, as `-` is. The parser climbs by the precedence; the
/// checker resolves an application through the declaration. The compiler holds no table of its own. There is no
/// associativity: two infix operators of one precedence in a row do not parse.
/// </summary>
public sealed class OperatorTable(IReadOnlyDictionary<(bool Infix, string Glyph), (OperatorDecl Declaration, int Precedence)> declared)
{
    /// <summary>No operator at all: how Operators.ck itself is read, before it has declared any.</summary>
    public static OperatorTable None { get; } = new(new Dictionary<(bool, string), (OperatorDecl, int)>());

    /// <summary>Every declaration, each glyph once per fixity.</summary>
    public IEnumerable<OperatorDecl> Declarations => declared.Values.Select(entry => entry.Declaration);

    public static OperatorTable Of(IEnumerable<OperatorDecl> declarations)
    {
        var declared = new Dictionary<(bool, string), (OperatorDecl, int)>();
        foreach (var declaration in declarations)
        {
            if (!declared.TryAdd((declaration.Infix, declaration.Glyph), (declaration, Precedence(declaration))))
            {
                throw new DiagnosticException(declaration.File, declaration.GlyphTokens[0].Span,
                    $"the {declaration.Fixity.Text} operator `{declaration.Glyph}` is declared twice", "Declare each operator once.");
            }
        }

        return new OperatorTable(declared);
    }

    public bool TryInfix(Token token, out int precedence) => TryFind(infix: true, token, out precedence);

    public bool TryPrefix(Token token, out int precedence) => TryFind(infix: false, token, out precedence);

    /// <summary>The declaration of the operator a parsed application carries.</summary>
    public OperatorDecl Declaration(OperatorExpression application) => Declaration(application.Infix, application.Operator);

    /// <summary>The declaration of the operator <paramref name="op"/> of that fixity, which the parser found declared.</summary>
    public OperatorDecl Declaration(bool infix, Token op) =>
        declared.TryGetValue((infix, op.Text), out var entry)
            ? entry.Declaration
            : throw new InvalidOperationException($"the parser let through the undeclared operator `{op.Text}`");

    private bool TryFind(bool infix, Token token, out int precedence)
    {
        var found = declared.TryGetValue((infix, token.Text), out var entry) && token.Kind == TokenKind.Punctuation;
        precedence = entry.Precedence;
        return found;
    }

    private static int Precedence(OperatorDecl declaration)
    {
        if (declaration.Precedence is not { } token || !IntegerLiterals.TryRead(token, out var value))
        {
            throw new DiagnosticException(declaration.File, (declaration.Precedence ?? declaration.GlyphTokens[0]).Span,
                $"the operator `{declaration.Glyph}` declares no precedence", "Declare one, as in `precedence: 9,`.");
        }

        return value <= int.MaxValue
            ? (int)value
            : throw new DiagnosticException(declaration.File, token.Span,
                $"the precedence {token.Text} of the operator `{declaration.Glyph}` is above the most this compiler holds, {int.MaxValue}",
                "Declare a smaller precedence; only the order between operators matters.");
    }
}
