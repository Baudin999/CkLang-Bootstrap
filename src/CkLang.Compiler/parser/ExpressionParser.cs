using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;
using static CkLang.Compiler.Lexer.Syntax;

namespace CkLang.Compiler.Parser;

/// <summary>
/// Reads expressions by precedence climbing over the operator table. Postfix tails, `.field`, `[index]` and
/// `::Type`, bind tighter than any infix operator.
/// </summary>
public sealed class ExpressionParser(TokenCursor cursor, TypeParser types, OperatorTable operators)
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
        (token => token.Is(OpenParen), parser => parser.ParseParen()),
        (token => token.Is(OpenBracket), parser => parser.ParseList()),
    ];

    /// <summary>Whether the token opens an expression.</summary>
    public static bool Begins(Token token) => Primaries.Any(primary => primary.Opens(token));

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
                throw new DiagnosticException(cursor.File, cursor.Current.Span, ErrorCodes.SamePrecedenceChain,
                    $"`{op.Text}` and `{cursor.Current.Text}` share a precedence, and operators do not associate",
                    "Group the chain with parentheses, as in `(a + b) + c`.");
            }

            left = new BinaryExpression(cursor.File, left, op, right);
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
            return new FieldExpression(cursor.File, expression, cursor.Take(), cursor.ExpectName(Expectations.FieldName));
        }

        if (cursor.Current.Is(OpenBracket))
        {
            return new IndexExpression(cursor.File, expression, cursor.Take(), Parse(), cursor.Expect(CloseBracket));
        }

        return cursor.Current.Is(PathSeparator)
            ? new CoerceExpression(cursor.File, expression, cursor.Take(), types.ParseCoercionTarget())
            : null;
    }

    private Expression ParsePrimary() =>
        Primaries.FirstOrDefault(primary => primary.Opens(cursor.Current)).Read?.Invoke(this)
        ?? throw cursor.Unexpected(Expectations.Expression);

    private IntegerExpression ParseInteger() => new(cursor.File, cursor.Take());

    private StringExpression ParseString() => new(cursor.File, cursor.Take());

    /// <summary>A name, or a record literal when `{ field:` follows it.</summary>
    private Expression ParseNamed() => StartsRecordLiteral() ? ParseRecord() : new NameExpression(cursor.File, cursor.Take());

    private ParenExpression ParseParen() => new(cursor.File, cursor.Take(), Parse(), cursor.Expect(CloseParen));

    private bool StartsRecordLiteral() =>
        cursor.Peek(1).Is(OpenBrace) && TokenCursor.IsName(cursor.Peek(FieldNameAhead)) && cursor.Peek(FieldColonAhead).Is(Colon);

    private RecordExpression ParseRecord()
    {
        var name = cursor.Take();
        var open = cursor.Take();
        var fields = new List<FieldInit>();
        FieldInit field;
        do
        {
            field = new FieldInit(cursor.File, cursor.ExpectName(Expectations.FieldName), cursor.Expect(Colon),
                Parse(), cursor.TakeIf(Comma));
            fields.Add(field);
        }
        while (field.Comma is not null);

        return new RecordExpression(cursor.File, name, open, fields, cursor.Expect(CloseBrace));
    }

    private ListExpression ParseList()
    {
        var open = cursor.Take();
        var elements = new List<ListElement>();
        if (!cursor.Current.Is(CloseBracket))
        {
            ListElement element;
            do
            {
                element = new ListElement(cursor.File, Parse(), cursor.TakeIf(Comma));
                elements.Add(element);
            }
            while (element.Comma is not null);
        }

        return new ListExpression(cursor.File, open, elements, cursor.Expect(CloseBracket));
    }
}
