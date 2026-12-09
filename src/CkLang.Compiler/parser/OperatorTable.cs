using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Parser;

/// <summary>
/// The one map from a glyph and its fixity to its declaration in Operators.ck and its precedence, higher binding
/// tighter. One glyph may be declared once infix and once prefix, as `-` is. The parser climbs by the precedence; the
/// checker resolves an application through the declaration. The compiler holds no table of its own. There is no
/// associativity property: two infix operators of one precedence in a row group left to right, as written, unless an
/// operator's result is never its own left operand (<see cref="OperatorDecl.Chains"/>), as a comparison's.
/// </summary>
public sealed class OperatorTable(IReadOnlyDictionary<(bool Infix, string Glyph), (OperatorDecl Declaration, int Precedence)> declared)
{
    /// <summary>No operator at all: how Operators.ck itself is read, before it has declared any.</summary>
    public static OperatorTable None { get; } = new(new Dictionary<(bool, string), (OperatorDecl, int)>());

    /// <summary>Every declaration, each glyph once per fixity.</summary>
    public IEnumerable<OperatorDecl> Declarations => declared.Values.Select(entry => entry.Declaration);

    /// <summary>The table of <paramref name="declarations"/>, or null when one is refused, its refusal reported into <paramref name="sink"/>.</summary>
    public static OperatorTable? Of(IEnumerable<OperatorDecl> declarations, ErrorSink sink)
    {
        var declared = new Dictionary<(bool, string), (OperatorDecl, int)>();
        foreach (var declaration in declarations)
        {
            if (Precedence(declaration, sink) is not { } precedence)
            {
                return null;
            }

            if (!declared.TryAdd((declaration.Infix, declaration.Glyph), (declaration, precedence)))
            {
                sink.Report(declaration.File.Place(declaration.GlyphTokens[0].Span),
                    $"the {declaration.Fixity.Text} operator `{declaration.Glyph}` is declared twice", "Declare each operator once.",
                    ErrorCodes.OperatorDeclaredTwice);
                return null;
            }
        }

        return new OperatorTable(declared);
    }

    public bool TryInfix(Token token, out int precedence) => TryFind(infix: true, token, out precedence);

    public bool TryPrefix(Token token, out int precedence) => TryFind(infix: false, token, out precedence);

    /// <summary>The declaration of the operator a parsed application carries, which the parser found declared.</summary>
    public OperatorDecl Declaration(OperatorExpression application) =>
        declared.TryGetValue((application.Infix, application.Operator.Text), out var entry)
            ? entry.Declaration
            : throw new InvalidOperationException($"the parser let through the undeclared operator `{application.Operator.Text}`");

    /// <summary>
    /// Holds a chain such as `a + b - c` to the one rule: after the right operand of <paramref name="applied"/>, the
    /// infix operator at <paramref name="cursor"/> shares its precedence, and the chain groups left to right when both
    /// operators chain. Otherwise, as `a &lt; b &lt; c`, it is refused.
    /// </summary>
    public void HoldChain(TokenCursor cursor, Token applied)
    {
        var next = cursor.Current;
        if (Chains(applied) && Chains(next))
        {
            return;
        }

        var stuck = Chains(applied) ? next : applied;
        throw cursor.Refuse(next.Span, $"`{applied.Text}` and `{next.Text}` cannot chain: the result of `{stuck.Text}` is never its own left operand",
            "Operators of one precedence chain left to right, as in `a + b - c`; compare each pair, as in `a < b && b < c`.",
            ErrorCodes.SamePrecedenceChain);
    }

    private bool Chains(Token op) => declared[(true, op.Text)].Declaration.Chains;

    private bool TryFind(bool infix, Token token, out int precedence)
    {
        var found = declared.TryGetValue((infix, token.Text), out var entry) && token.Kind == TokenKind.Punctuation;
        precedence = entry.Precedence;
        return found;
    }

    /// <summary>The precedence <paramref name="declaration"/> declares, or null when it is refused.</summary>
    private static int? Precedence(OperatorDecl declaration, ErrorSink sink)
    {
        if (declaration.Precedence is not { } token)
        {
            sink.Report(declaration.File.Place(declaration.GlyphTokens[0].Span),
                $"the operator `{declaration.Glyph}` declares no precedence", "Declare one, as in `precedence: 9,`.",
                ErrorCodes.OperatorWithoutPrecedence);
            return null;
        }

        if (IntegerLiterals.TryRead(token, out var value) && value <= int.MaxValue)
        {
            return (int)value;
        }

        sink.Report(declaration.File.Place(token.Span),
            $"the precedence {token.Text} of the operator `{declaration.Glyph}` is above the most this compiler holds, {int.MaxValue}",
            "Declare a smaller precedence; only the order between operators matters.",
            ErrorCodes.PrecedenceTooLarge);
        return null;
    }
}
