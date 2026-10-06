using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;
using static CkLang.Compiler.Lexer.Syntax;

namespace CkLang.Compiler.Parser;

/// <summary>
/// The one reader of expressions, by precedence climbing over the operator table. Postfix tails, `.field`, `[index]`,
/// `(arguments)` and `::`, bind tighter than any infix operator. A block, which `if` reads, comes from
/// <paramref name="block"/>, the reader of statements.
/// </summary>
public sealed class ExpressionParser(TokenCursor cursor, TypeParser types, OperatorTable operators, Func<Block> block)
{
    /// <summary>`Name {` and then `field:` is a record literal; anything else after a name is not.</summary>
    private const int FieldNameAhead = 2;

    private const int FieldColonAhead = 3;

    /// <summary>
    /// Every primary expression: the token that opens it, and how it is read. The `::` target rule asks the same
    /// table which tokens open an expression, so a new primary is one row here.
    /// </summary>
    private static readonly IReadOnlyList<(Func<Token, bool> Opens, Func<ExpressionParser, Expression> Read)> Primaries =
    [
        (token => token.Kind == TokenKind.Integer, parser => parser.ParseInteger()),
        (token => token.Kind == TokenKind.String, parser => parser.ParseString()),
        (TokenCursor.IsName, parser => parser.ParseNamed()),
        (token => token.Is(Trait), parser => parser.ParseWitness()),
        (token => token.Is(If), parser => parser.ParseIf()),
        (token => token.Is(OpenParen), parser => parser.ParseParen()),
        (token => token.Is(OpenBracket), parser => parser.ParseList()),
    ];

    /// <summary>Whether the token opens an expression.</summary>
    public static bool Begins(Token token) => Primaries.Any(primary => primary.Opens(token));

    private SourceText File => cursor.File;

    public Expression Parse() => ParseBinary(0);

    private Expression ParseBinary(int minimum)
    {
        var left = ParsePostfix();
        while (operators.TryInfix(cursor.Current, out var precedence) && precedence >= minimum)
        {
            var op = cursor.Take();
            var right = ParseBinary(precedence + 1);
            if (operators.TryInfix(cursor.Current, out var next) && next == precedence)
            {
                throw new DiagnosticException(File, cursor.Current.Span, ErrorCodes.SamePrecedenceChain,
                    $"`{op.Text}` and `{cursor.Current.Text}` share a precedence, and operators do not associate",
                    "Group the chain with parentheses, as in `(a + b) + c`.");
            }

            left = new BinaryExpression(File, left, op, right);
        }

        return left;
    }

    private Expression ParsePostfix()
    {
        var expression = ParsePrimary();
        while (ParseTail(expression) is { } longer)
        {
            expression = longer;
        }

        return expression;
    }

    /// <summary>The expression with one more postfix tail, or null when no tail follows.</summary>
    private Expression? ParseTail(Expression expression)
    {
        if (cursor.Current.Is(Dot))
        {
            return new FieldExpression(File, expression, cursor.Take(), cursor.ExpectName(Expectations.FieldName));
        }

        if (cursor.Current.Is(OpenBracket))
        {
            return new IndexExpression(File, expression, cursor.Take(), Parse(), cursor.Expect(CloseBracket));
        }

        if (cursor.Current.Is(OpenParen))
        {
            return new CallExpression(File, expression, cursor.Take(), ParseElements(CloseParen), cursor.Expect(CloseParen));
        }

        return cursor.Current.Is(PathSeparator) ? ParseDoubleColon(expression) : null;
    }

    /// <summary>`a::T`, or `a::&lt;T&gt;`; which of a path or a coercion it is, the checker decides.</summary>
    private DoubleColonExpression ParseDoubleColon(Expression left)
    {
        var separator = cursor.Take();
        return cursor.Current.Is(Less)
            ? new DoubleColonExpression(File, left, separator, null, types.ParseArguments())
            : new DoubleColonExpression(File, left, separator, types.ParseCoercionTarget(), null);
    }

    /// <summary>`trait`, the witness an operator's body calls its trait's method on, as in `trait.add(a, b)`.</summary>
    private NameExpression ParseWitness() => new(File, cursor.Take());

    private IfExpression ParseIf() => new(File, cursor.Take(), Parse(), block(), cursor.ExpectWord(Else), block());

    private Expression ParsePrimary() =>
        Primaries.FirstOrDefault(primary => primary.Opens(cursor.Current)).Read?.Invoke(this)
        ?? throw cursor.Unexpected(Expectations.Expression);

    private IntegerExpression ParseInteger() => new(File, cursor.Take());

    private StringExpression ParseString() => new(File, cursor.Take());

    /// <summary>A name, or a record literal when `{ field:` follows it.</summary>
    private Expression ParseNamed() => StartsRecordLiteral() ? ParseRecord() : new NameExpression(File, cursor.Take());

    private ParenExpression ParseParen() => new(File, cursor.Take(), Parse(), cursor.Expect(CloseParen));

    private bool StartsRecordLiteral() =>
        cursor.Peek(1).Is(OpenBrace) && TokenCursor.IsName(cursor.Peek(FieldNameAhead)) && cursor.Peek(FieldColonAhead).Is(Colon);

    private RecordExpression ParseRecord()
    {
        var name = cursor.Take();
        var open = cursor.Take();
        var fields = cursor.Separated(() => new FieldInit(File, cursor.ExpectName(Expectations.FieldName),
            cursor.Expect(Colon), Parse(), cursor.TakeIf(Comma)));
        return new RecordExpression(File, name, open, fields, cursor.Expect(CloseBrace));
    }

    private ListExpression ParseList() =>
        new(File, cursor.Take(), ParseElements(CloseBracket), cursor.Expect(CloseBracket));

    /// <summary>The elements of a list literal or the arguments of a call, none or more before <paramref name="close"/>.</summary>
    private List<ListElement> ParseElements(string close) =>
        cursor.Separated(() => new ListElement(File, Parse(), cursor.TakeIf(Comma)), close);
}
