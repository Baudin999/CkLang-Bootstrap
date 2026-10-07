using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;
using static CkLang.Compiler.Lexer.Syntax;

namespace CkLang.Compiler.Parser;

/// <summary>
/// The one reader of expressions, and of the blocks of statements an `if`, a comprehension, a loop and a function body
/// hold, one recursive descent. Expressions read by precedence climbing over the operator table. Postfix tails,
/// `.field`, `[index]`, `(arguments)` and the coercion `::&lt;T&gt;`, bind tighter than any infix operator. `a::b` is
/// always a path. A `for` clause heads a `for` loop and a comprehension alike. A lambda, `n =&gt; n &gt; 2`, is a primary
/// expression, except in a comprehension's head, which `=&gt;` ends. A match arm's body without braces, one expression
/// or one write, ends at the `|` of the next arm.
/// </summary>
public sealed class ExpressionParser(TokenCursor cursor, TypeParser types, OperatorTable operators)
{
    /// <summary>`{` and then `field:` after a name or a path is a record literal; anything else is not.</summary>
    private const int FieldColonAhead = 2;

    /// <summary>Every primary expression: the token that opens it, and how it is read. A new primary is one row here.</summary>
    private static readonly IReadOnlyList<(Func<Token, bool> Opens, Func<ExpressionParser, Expression> Read)> Primaries =
    [
        (token => token.Kind == TokenKind.Integer, parser => parser.ParseInteger()),
        (token => token.Kind == TokenKind.String, parser => parser.ParseString()),
        (TokenCursor.IsName, parser => parser.ParseNamed()),
        (token => token.Is(Trait), parser => parser.ParseWitness()),
        (token => token.Is(If), parser => parser.ParseIf()),
        (token => token.Is(Match), parser => parser.ParseMatch()),
        (token => token.Is(OpenParen), parser => parser.ParseParen()),
        (token => token.Is(OpenBracket), parser => parser.ParseList()),
    ];

    /// <summary>
    /// The glyph that ends the expression the parser reads here, or null: `=&gt;` in a comprehension's head, where it
    /// opens no lambda, and `|` in a match arm's body without braces, where it is no operator.
    /// </summary>
    private string? _stop;

    private SourceText File => cursor.File;

    public Expression Parse() => ParseBinary(0);

    private Expression ParseBinary(int minimum)
    {
        var left = ParsePostfix();
        while (Infix(out var precedence) && precedence >= minimum)
        {
            var op = cursor.Take();
            var right = ParseBinary(precedence + 1);
            if (Infix(out var next) && next == precedence)
            {
                throw new DiagnosticException(File, cursor.Current.Span,
                    $"`{op.Text}` and `{cursor.Current.Text}` share a precedence, and operators do not associate",
                    "Group the chain with parentheses, as in `(a + b) + c`.", code: ErrorCodes.SamePrecedenceChain);
            }

            left = new BinaryExpression(File, left, op, right);
        }

        return left;
    }

    /// <summary>Whether the current token is an infix operator, with its precedence, where no stop ends the expression.</summary>
    private bool Infix(out int precedence)
    {
        precedence = 0;
        return !(_stop is { } stop && cursor.Current.Is(stop)) && operators.TryInfix(cursor.Current, out precedence);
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
            return new IndexExpression(File, expression, cursor.Take(), Within(null, Parse), cursor.Expect(CloseBracket));
        }

        if (cursor.Current.Is(OpenParen))
        {
            return new CallExpression(File, expression, cursor.Take(), ParseElements(CloseParen), cursor.Expect(CloseParen));
        }

        return cursor.Current.Is(CoercionOpen) ? ParseCoercion(expression) : null;
    }

    private CoercionExpression ParseCoercion(Expression value) =>
        new(File, value, cursor.Take(), types.ParseType(), cursor.ExpectClosing());

    /// <summary>`trait`, the witness an operator's body calls its trait's method on, as in `trait.add(a, b)`.</summary>
    private NameExpression ParseWitness() => new(File, cursor.Take());

    /// <summary>`if c { … }`, then no `else`, or `else` and a block, or a block without braces of the next `if`.</summary>
    private IfExpression ParseIf()
    {
        var ifWord = cursor.Take();
        var condition = Parse();
        var then = ParseBlock();
        var elseWord = cursor.Current.Is(Else) ? cursor.Take() : null;
        var otherwise = elseWord is null ? null : cursor.Current.Is(If) ? Block.Braceless(ParseIf()) : ParseBlock();
        return new IfExpression(File, ifWord, condition, then, elseWord, otherwise);
    }

    /// <summary>`match subject { | pattern =&gt; body … }`, one arm or more, each opened by `|`.</summary>
    private MatchExpression ParseMatch()
    {
        var matchWord = cursor.Take();
        var subject = Parse();
        var open = cursor.Expect(OpenBrace);
        var arms = new List<MatchArm>();
        do
        {
            arms.Add(new MatchArm(File, cursor.Expect(Bar), ParsePattern(), cursor.Expect(Yields), Within(Bar, ParseArm)));
        }
        while (!cursor.Current.Is(CloseBrace));

        return new MatchExpression(File, matchWord, subject, open, arms, cursor.Expect(CloseBrace));
    }

    /// <summary>
    /// `0`, `Some(v)`, `Some { a, b }`, a variant by its path, as `Shape::Circle { r }` or `Option&lt;Int&gt;::None`, a
    /// bare name, `None` or `_`, or a binding with its type, `n: Shape` or `sq: Square`.
    /// </summary>
    private MatchPattern ParsePattern()
    {
        if (cursor.Current.Kind == TokenKind.Integer)
        {
            return new MatchPattern(File, ParseInteger(), null, null, null);
        }

        var path = ParseSegments(Expectations.Pattern);
        var values = cursor.Current.Is(OpenParen)
            ? types.ParseParameters(OpenParen, CloseParen, Expectations.BindingName, typed: false)
            : cursor.Current.Is(OpenBrace)
                ? types.ParseParameters(OpenBrace, CloseBrace, Expectations.FieldName, typed: false)
                : null;
        return values is null && PathSegment.Bare(path) is { } name
            ? new MatchPattern(File, null, null, null, cursor.Current.Is(Colon)
                ? new Parameter(File, name, cursor.Take(), types.ParseType(), null)
                : new Parameter(File, name, null, null, null))
            : new MatchPattern(File, null, path, values, null);
    }

    /// <summary>
    /// The body of a match arm: a block, or without braces one expression, or one write, as in
    /// `| 0 =&gt; even with mut even ++ [n]`, which the next arm's `|` ends without a `;`.
    /// </summary>
    private Block ParseArm()
    {
        if (cursor.Current.Is(OpenBrace))
        {
            return ParseBlock();
        }

        var expression = Parse();
        return cursor.Current.Is(With) ? Block.Braceless(ParseWrite(expression, closed: false)) : Block.Braceless(expression);
    }

    private Expression ParsePrimary() =>
        StartsLambda() ? ParseLambda()
        : Primaries.FirstOrDefault(primary => primary.Opens(cursor.Current)).Read?.Invoke(this)
        ?? throw cursor.Unexpected(Expectations.Expression);

    /// <summary>Whether `=&gt;` follows a name or a parenthesized list here, which opens a lambda outside a comprehension's head.</summary>
    private bool StartsLambda()
    {
        var after = TokenCursor.IsName(cursor.Current) ? 1
            : cursor.Current.Is(OpenParen) ? cursor.Matching(0, OpenParen, CloseParen)
            : 0;
        return _stop != Yields && after > 0 && cursor.Peek(after).Is(Yields);
    }

    /// <summary>`n =&gt; body`, or `(a: Arc, b) =&gt; body`, whose parameters may leave out their types.</summary>
    private LambdaExpression ParseLambda()
    {
        var list = cursor.Current.Is(OpenParen)
            ? types.ParseParameters(OpenParen, CloseParen, Expectations.BindingName, typed: false, empty: true)
            : null;
        var bare = list is null ? new Parameter(File, cursor.Take(), null, null, null) : null;
        return new LambdaExpression(File, list, bare, cursor.Expect(Yields), ParseBody());
    }

    /// <summary>The body after `=&gt;` of a lambda or a comprehension: a block, or one expression without braces.</summary>
    private Block ParseBody() => cursor.Current.Is(OpenBrace) ? ParseBlock() : Block.Braceless(Parse());

    /// <summary><paramref name="read"/> with <see cref="_stop"/> set to <paramref name="stop"/>, and then restored.</summary>
    private T Within<T>(string? stop, Func<T> read)
    {
        var was = _stop;
        _stop = stop;
        var value = read();
        _stop = was;
        return value;
    }

    private IntegerExpression ParseInteger() => new(File, cursor.Take());

    private StringExpression ParseString() => new(File, cursor.Take());

    /// <summary>
    /// A path, or a name when it is one bare segment, or a record literal when `{ field:` follows either. An effect row
    /// reads its entries here too, so a row never holds a type.
    /// </summary>
    public Expression ParseNamed()
    {
        var segments = ParseSegments(Expectations.PathName);
        if (StartsRecordLiteral())
        {
            return ParseRecord(segments);
        }

        return PathSegment.Bare(segments) is { } bare ? new NameExpression(File, bare) : new PathExpression(File, segments);
    }

    /// <summary>The names of a path, `a::b`, each with its type arguments; the first is read as <paramref name="first"/>.</summary>
    private List<PathSegment> ParseSegments(string first)
    {
        List<PathSegment> segments = [new(File, null, cursor.ExpectName(first), ParseSegmentArguments())];
        while (cursor.Current.Is(PathSeparator))
        {
            segments.Add(new(File, cursor.Take(), cursor.ExpectName(Expectations.PathName), ParseSegmentArguments()));
        }

        return segments;
    }

    /// <summary>
    /// The `&lt;…&gt;` after a path's name, read as its type arguments when `::`, `::&lt;` or `(` follows the `&gt;`.
    /// Comparisons never chain, so `a &lt; b &gt; c` can be nothing else; any other `&lt;` is a comparison.
    /// </summary>
    private TypeArguments? ParseSegmentArguments() =>
        cursor.Current.Is(Less) && ArgumentsEnd(0) is { } end && ContinuesPath(cursor.PeekClosing(end)) ? types.ParseArguments() : null;

    /// <summary>Whether a path goes on after this token: a `::` and its next name, a coercion, or a call's `(`.</summary>
    private static bool ContinuesPath(Token next) => next.Is(PathSeparator) || next.Is(CoercionOpen) || next.Is(OpenParen);

    /// <summary>
    /// One past the `&gt;` of the type arguments the `&lt;` <paramref name="open"/> tokens ahead opens, or null when
    /// the tokens there are no `&lt;A, 8&gt;`. It only peeks.
    /// </summary>
    private int? ArgumentsEnd(int open) => TokenCursor.SeparatedEnd(cursor.PeekClosing, open + 1, at => ArgumentEnd(at), Greater);

    /// <summary>
    /// One past the type argument <paramref name="at"/> tokens ahead, an integer size or a name with arguments of its
    /// own, or null when none starts there.
    /// </summary>
    private int? ArgumentEnd(int at)
    {
        var argument = cursor.PeekClosing(at);
        if (argument.Kind == TokenKind.Integer)
        {
            return at + 1;
        }

        if (!TokenCursor.IsName(argument))
        {
            return null;
        }

        return cursor.PeekClosing(at + 1).Is(Less) ? ArgumentsEnd(at + 1) : at + 1;
    }

    private ParenExpression ParseParen() => new(File, cursor.Take(), Within(null, Parse), cursor.Expect(CloseParen));

    private bool StartsRecordLiteral() =>
        cursor.Current.Is(OpenBrace) && TokenCursor.IsName(cursor.Peek(1)) && cursor.Peek(FieldColonAhead).Is(Colon);

    private RecordExpression ParseRecord(IReadOnlyList<PathSegment> name)
    {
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

        var head = Within(Yields, ParseFor);
        var ifWord = cursor.Current.Is(If) ? cursor.Take() : null;
        var filter = ifWord is null ? new TrueExpression(File) : Within(Yields, Parse);
        return new ComprehensionExpression(File, open, head, ifWord, filter, cursor.Expect(Yields),
            Within(null, ParseBody), cursor.Expect(CloseBracket));
    }

    /// <summary>The elements of a list literal or the arguments of a call, none or more before <paramref name="close"/>.</summary>
    private List<ListElement> ParseElements(string close) =>
        Within(null, () => cursor.Separated(() => new ListElement(File, Parse(), cursor.TakeIf(Comma)), close));

    /// <summary>A block: its statements, then the expression that ends it, if one does. No stop ends an expression in it.</summary>
    public Block ParseBlock() => Within(null, ParseStatements);

    private Block ParseStatements()
    {
        var open = cursor.Expect(OpenBrace);
        var statements = new List<Statement>();
        Expression? tail = null;
        while (!cursor.Current.Is(CloseBrace) && tail is null)
        {
            if (cursor.Current.Is(Let))
            {
                statements.Add(ParseLet());
            }
            else if (cursor.Current.Is(While))
            {
                statements.Add(ParseWhile());
            }
            else if (cursor.Current.Is(For))
            {
                statements.Add(new ForStatement(File, ParseFor(), ParseBlock()));
            }
            else if (cursor.Current.Is(If))
            {
                tail = ParseBranching(statements, ParseIf, conditional => new IfStatement(File, conditional));
            }
            else if (cursor.Current.Is(Match))
            {
                tail = ParseBranching(statements, ParseMatch, match => new MatchStatement(File, match));
            }
            else
            {
                var expression = Parse();
                if (cursor.Current.Is(With))
                {
                    statements.Add(ParseWrite(expression, closed: true));
                }
                else
                {
                    tail = expression;
                }
            }
        }

        return new Block(File, open, statements, tail, cursor.Expect(CloseBrace));
    }

    /// <summary>
    /// An `if` or a `match` that opens a statement, which <paramref name="read"/> reads. Before the block's `}` it is
    /// the block's tail; anywhere else it is a statement, made by <paramref name="statement"/> and added to
    /// <paramref name="statements"/>, and no tail.
    /// </summary>
    private T? ParseBranching<T>(List<Statement> statements, Func<T> read, Func<T, Statement> statement)
        where T : Expression
    {
        var branching = read();
        if (cursor.Current.Is(CloseBrace))
        {
            return branching;
        }

        statements.Add(statement(branching));
        return null;
    }

    /// <summary>`target with mut value`, ended by a `;` when it is <paramref name="closed"/>, as in a block.</summary>
    private WithMutStatement ParseWrite(Expression target, bool closed) =>
        new(File, target, cursor.Take(), cursor.ExpectWord(Mut), Parse(), closed ? cursor.Expect(Semicolon) : null);

    private LetStatement ParseLet()
    {
        var let = cursor.Take();
        var mut = cursor.Current.Is(Mut) ? cursor.Take() : null;
        return new LetStatement(File, let, mut, cursor.ExpectName(Expectations.BindingName), cursor.Expect(Colon),
            types.ParseType(), cursor.Expect(EqualsSign), Parse(), cursor.Expect(Semicolon));
    }

    /// <summary>`for n in l` or `for (n, i) in l`, the head of a `for` loop and of a comprehension.</summary>
    private ForClause ParseFor()
    {
        var forWord = cursor.Take();
        var open = cursor.TakeIf(OpenParen);
        var value = new LoopVariable(File, cursor.ExpectName(Expectations.BindingName));
        var comma = open is null ? null : cursor.Expect(Comma);
        var index = comma is null ? null : new LoopVariable(File, cursor.ExpectName(Expectations.BindingName));
        var close = open is null ? null : cursor.Expect(CloseParen);
        return new ForClause(File, forWord, open, value, comma, index, close, cursor.ExpectWord(In), Parse());
    }

    private WhileStatement ParseWhile()
    {
        var keyword = cursor.Take();
        if (!cursor.Current.Is(Less))
        {
            throw new DiagnosticException(File, keyword.Span,
                "a `while` loop must declare its iteration bound: `while<N>` — there is no unbounded loop; indefinite work is a scheduled actor",
                "Write the most iterations this loop may take, as in `while<16> n < 10 { ... }`.",
                code: ErrorCodes.UnboundedWhile);
        }

        var open = cursor.Take();
        var bound = cursor.Current.Kind == TokenKind.Integer
            ? cursor.Take()
            : throw cursor.Unexpected(Expectations.IntegerBound);
        return new WhileStatement(File, keyword, open, bound, cursor.Expect(Greater), Parse(),
            ParseBlock());
    }
}
