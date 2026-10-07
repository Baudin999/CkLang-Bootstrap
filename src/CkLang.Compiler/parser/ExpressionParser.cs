using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;
using static CkLang.Compiler.Lexer.Syntax;

namespace CkLang.Compiler.Parser;

/// <summary>
/// The one reader of expressions, by precedence climbing over the operator table. Postfix tails, `.field`, `[index]`,
/// `(arguments)` and the coercion `::&lt;T&gt;`, bind tighter than any infix operator. `a::b` is always a path. A block, which `if` reads, comes from
/// <paramref name="block"/>, the reader of statements, and a comprehension's `for` clause from <paramref name="clause"/>,
/// which reads a `for` loop's too.
/// </summary>
public sealed class ExpressionParser(TokenCursor cursor, TypeParser types, OperatorTable operators, Func<Block> block,
    Func<ForClause> clause)
{
    /// <summary>`Name {` and then `field:` is a record literal; anything else after a name is not.</summary>
    private const int FieldNameAhead = 2;

    private const int FieldColonAhead = 3;

    /// <summary>Every primary expression: the token that opens it, and how it is read. A new primary is one row here.</summary>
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
                throw new DiagnosticException(File, cursor.Current.Span,
                    $"`{op.Text}` and `{cursor.Current.Text}` share a precedence, and operators do not associate",
                    "Group the chain with parentheses, as in `(a + b) + c`.", code: ErrorCodes.SamePrecedenceChain);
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

        return cursor.Current.Is(CoercionOpen) ? ParseCoercion(expression) : null;
    }

    private CoercionExpression ParseCoercion(Expression value) =>
        new(File, value, cursor.Take(), types.ParseType(), cursor.Expect(Greater));

    /// <summary>`trait`, the witness an operator's body calls its trait's method on, as in `trait.add(a, b)`.</summary>
    private NameExpression ParseWitness() => new(File, cursor.Take());

    /// <summary>`if c { … }`, then no `else`, or `else` and a block, or a block without braces of the next `if`.</summary>
    public IfExpression ParseIf()
    {
        var ifWord = cursor.Take();
        var condition = Parse();
        var then = block();
        var elseWord = cursor.Current.Is(Else) ? cursor.Take() : null;
        var otherwise = elseWord is null ? null : cursor.Current.Is(If) ? new Block(File, null, [], ParseIf(), null) : block();
        return new IfExpression(File, ifWord, condition, then, elseWord, otherwise);
    }

    private Expression ParsePrimary() =>
        Primaries.FirstOrDefault(primary => primary.Opens(cursor.Current)).Read?.Invoke(this)
        ?? throw cursor.Unexpected(Expectations.Expression);

    private IntegerExpression ParseInteger() => new(File, cursor.Take());

    private StringExpression ParseString() => new(File, cursor.Take());

    /// <summary>
    /// A record literal when `{ field:` follows the name; else a path, or a name when it is one bare segment. An effect
    /// row reads its entries here too, so a row never holds a type.
    /// </summary>
    public Expression ParseNamed()
    {
        if (StartsRecordLiteral())
        {
            return ParseRecord();
        }

        List<PathSegment> segments = [new(File, null, cursor.ExpectName(Expectations.PathName), ParseSegmentArguments())];
        while (cursor.Current.Is(PathSeparator))
        {
            segments.Add(new(File, cursor.Take(), cursor.ExpectName(Expectations.PathName), ParseSegmentArguments()));
        }

        return segments is [{ Arguments: null } bare] ? new NameExpression(File, bare.Name) : new PathExpression(File, segments);
    }

    /// <summary>
    /// The `&lt;…&gt;` after a path's name, read as its type arguments when `::`, `::&lt;` or `(` follows the `&gt;`.
    /// Comparisons never chain, so `a &lt; b &gt; c` can be nothing else; any other `&lt;` is a comparison.
    /// </summary>
    private TypeArguments? ParseSegmentArguments() =>
        cursor.Current.Is(Less) && ArgumentsEnd(0) is { } end && ContinuesPath(cursor.Peek(end)) ? types.ParseArguments() : null;

    /// <summary>Whether a path goes on after this token: a `::` and its next name, a coercion, or a call's `(`.</summary>
    private static bool ContinuesPath(Token next) => next.Is(PathSeparator) || next.Is(CoercionOpen) || next.Is(OpenParen);

    /// <summary>
    /// One past the `&gt;` of the type arguments the `&lt;` <paramref name="open"/> tokens ahead opens, or null when
    /// the tokens there are no `&lt;A, 8&gt;`. It only peeks.
    /// </summary>
    private int? ArgumentsEnd(int open) => TokenCursor.SeparatedEnd(cursor.Peek, open + 1, at => ArgumentEnd(at), Greater);

    /// <summary>
    /// One past the type argument <paramref name="at"/> tokens ahead, an integer size or a name with arguments of its
    /// own, or null when none starts there.
    /// </summary>
    private int? ArgumentEnd(int at)
    {
        var argument = cursor.Peek(at);
        if (argument.Kind == TokenKind.Integer)
        {
            return at + 1;
        }

        if (!TokenCursor.IsName(argument))
        {
            return null;
        }

        return cursor.Peek(at + 1).Is(Less) ? ArgumentsEnd(at + 1) : at + 1;
    }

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

    /// <summary>
    /// A list literal, or a comprehension when `for` follows the `[`: `[for n in l if cond => value]`, whose filter
    /// is optional and true when absent, and so are the braces around its body.
    /// </summary>
    private Expression ParseList()
    {
        var open = cursor.Take();
        if (!cursor.Current.Is(For))
        {
            return new ListExpression(File, open, ParseElements(CloseBracket), cursor.Expect(CloseBracket));
        }

        var head = clause();
        var ifWord = cursor.Current.Is(If) ? cursor.Take() : null;
        var filter = ifWord is null ? new TrueExpression(File) : Parse();
        var yields = cursor.Expect(Yields);
        var body = cursor.Current.Is(OpenBrace) ? block() : new Block(File, null, [], Parse(), null);
        return new ComprehensionExpression(File, open, head, ifWord, filter, yields, body, cursor.Expect(CloseBracket));
    }

    /// <summary>The elements of a list literal or the arguments of a call, none or more before <paramref name="close"/>.</summary>
    private List<ListElement> ParseElements(string close) =>
        cursor.Separated(() => new ListElement(File, Parse(), cursor.TakeIf(Comma)), close);
}
