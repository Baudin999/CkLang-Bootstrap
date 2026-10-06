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

    private Expression ParsePrimary()
    {
        var current = cursor.Current;
        if (current.Kind == TokenKind.Integer)
        {
            return new IntegerExpression(cursor.File, cursor.Take());
        }

        if (current.Kind == TokenKind.String)
        {
            return new StringExpression(cursor.File, cursor.Take());
        }

        if (TokenCursor.IsName(current))
        {
            return StartsRecordLiteral() ? ParseRecord() : new NameExpression(cursor.File, cursor.Take());
        }

        if (current.Is(OpenParen))
        {
            return new ParenExpression(cursor.File, cursor.Take(), Parse(), cursor.Expect(CloseParen));
        }

        return current.Is(OpenBracket) ? ParseList() : throw cursor.Unexpected(Expectations.Expression);
    }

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
