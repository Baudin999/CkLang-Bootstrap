using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;
using static CkLang.Compiler.Lexer.Syntax;

namespace CkLang.Compiler.Parser;

/// <summary>
/// The one reader of expressions, and of the blocks of statements an `if`, a comprehension, a loop and a function body
/// hold, one recursive descent. Expressions read by precedence climbing over the operator table, whose prefix operators
/// take an operand that binds tighter than they do, so `!!a` is `!(!a)` and `-a * b` is `(-a) * b`. A `-` before an
/// integer is no operator but the literal's sign, so `-128` is one literal. Postfix tails,
/// `.field`, `[index]`, `(arguments)` and the coercion `::&lt;T&gt;`, bind tighter than any infix operator, and so does
/// a type test, `s is P`. `a::b` is always a path. A `for` clause heads a `for` loop and a comprehension alike. A
/// lambda, `n =&gt; n &gt; 2`, is a primary expression, except in a comprehension's head, which `=&gt;` ends. A match arm's body without braces, one expression
/// or one write, ends at the `|` of the next arm. `target = value` reads as a write wherever a statement may stand; the
/// checker holds it to an imperative region. A pipe, `a |&gt; f |&gt; (n: Int) =&gt; n * 2`, binds looser than every
/// operator and than `=&gt;`: a lambda's body without braces is one expression without a pipe, so a lambda step ends at
/// the next `|&gt;`, and a `|&gt;` inside parentheses, brackets or a block stays in it.
/// </summary>
public sealed class ExpressionParser(TokenCursor cursor, TypeParser types, PathReader paths, OperatorTable operators)
{
    /// <summary>`{` and then `field:` after a name or a path is a record literal; anything else is not.</summary>
    private const int FieldColonAhead = 2;

    /// <summary>Every primary expression: the token that opens it, and how it is read. A new primary is one row here.</summary>
    private static readonly IReadOnlyList<(Func<Token, bool> Opens, Func<ExpressionParser, string?, Expression> Read)> Primaries =
    [
        (token => token.Kind == TokenKind.String, (parser, _) => parser.ParseString()),
        (token => token.Kind == TokenKind.Char, (parser, _) => parser.ParseChar()),
        (token => token.Is(Not), (parser, _) => throw parser.NotOnAValue()),
        (token => token.Is(True) || token.Is(False), (parser, _) => parser.ParseBool()),
        (TokenCursor.IsName, (parser, stop) => parser.ParseNamed(stop)),
        (token => token.Is(Trait), (parser, _) => parser.ParseWitness()),
        (token => token.Is(If), (parser, stop) => parser.ParseIf(stop)),
        (token => token.Is(Match), (parser, stop) => parser.ParseMatch(stop, mut: null)),
        (token => token.Is(Await), (parser, stop) => parser.ParseAwait(stop)),
        (token => token.Is(OpenParen), (parser, _) => parser.ParseParen()),
        (token => token.Is(OpenBracket), (parser, _) => parser.ParseList()),
    ];

    private SourceText File => cursor.File;

    /// <summary>
    /// An expression, ended by <paramref name="stop"/> when it is not null: `=&gt;` in a comprehension's head, where it
    /// opens no lambda, and `|` in a match arm's body without braces, where it is no operator. A block, a list, a
    /// call's arguments, an index and parentheses each read what they hold with no stop.
    /// </summary>
    public Expression Parse(string? stop = null)
    {
        var operand = ParseBinary(0, stop);
        if (!cursor.Current.Is(Pipe))
        {
            return operand;
        }

        var steps = new List<PipeStep>();
        while (cursor.Current.Is(Pipe))
        {
            steps.Add(new PipeStep(File, cursor.Take(), ParseStep(stop)));
        }

        return new PipeExpression(File, operand, steps);
    }

    /// <summary>
    /// A step of a pipe, after its `|&gt;`: a lambda, or a function by its name or its path. A step is never a call: the
    /// pipe calls it on the value coming down, and a function of more parameters becomes a step through a lambda.
    /// </summary>
    private Expression ParseStep(string? stop)
    {
        if (StartsLambda(stop))
        {
            return ParseLambda(stop);
        }

        var step = Named(ParseSegments(Expectations.Step));
        if (cursor.Current.Is(OpenParen))
        {
            throw cursor.Refuse(cursor.Current.Span,
                "a step is a function by its name, never a call: the pipe calls it on the value coming down",
                "A function of more parameters becomes a step through a lambda, as in `|> (n: Int) => scale(2, n)`.", ErrorCodes.PipeStepCall);
        }

        return step;
    }

    private Expression ParseBinary(int minimum, string? stop)
    {
        var left = operators.TryPrefix(cursor.Current, out var prefix) && !StartsNumber()
            ? ParsePrefix(prefix, stop)
            : ParsePostfix(stop);
        if (cursor.Current.Is(Is))
        {
            left = ParseIs(left);
        }

        while (Infix(stop, out var precedence) && precedence >= minimum)
        {
            var op = cursor.Take();
            var right = ParseBinary(precedence + 1, stop);
            if (Infix(stop, out var next) && next == precedence)
            {
                operators.HoldChain(cursor, op);
            }

            left = new BinaryExpression(File, left, op, right);
        }

        return left;
    }

    /// <summary>A prefix operator and its operand, which binds tighter than <paramref name="precedence"/>.</summary>
    private PrefixExpression ParsePrefix(int precedence, string? stop)
    {
        var op = cursor.Take();
        var operand = ParseBinary(precedence + 1, stop);
        return new PrefixExpression(File, op, operand);
    }

    /// <summary>
    /// `s is P`, `t is i32` or `s is not P`, which binds tighter than every operator: the value on its left, and the case
    /// it tests, named bare or by its path. A test that binds a variant's values is a later vertical.
    /// </summary>
    private IsExpression ParseIs(Expression subject)
    {
        var isWord = cursor.Take();
        var notWord = cursor.Current.Is(Not) ? cursor.Take() : null;
        var path = ParseSegments(Expectations.Case, cases: true);
        if (cursor.Current.Is(OpenParen))
        {
            throw cursor.Refuse(cursor.Current.Span,
                "a test that binds a variant's values, as in `o is Some(v)`, is a later vertical",
                "Test the variant alone, as in `o is Some`, and bind its values with `match`.",
                ErrorCodes.IsBindsValues);
        }

        return new IsExpression(File, subject, isWord, notWord, Case(path, null));
    }

    /// <summary>`await` and the expression it waits on, which binds as tightly as a call: `await f(x) + 1` adds to the answer.</summary>
    private AwaitExpression ParseAwait(string? stop) => new(File, cursor.Take(), ParsePostfix(stop));

    /// <summary>`not` opens no expression: it negates a type test after `is`, and never a value.</summary>
    private ReportedRefusal NotOnAValue() => cursor.Refuse(cursor.Current.Span,
        "`not` negates a type test, as in `s is not P`, and never a value",
        "`not` is a type operator and follows `is`; a Bool value is negated with `!`, as in `!done`.",
        ErrorCodes.NotOnAValue);

    /// <summary>Whether the current token is an infix operator, with its precedence, and not the <paramref name="stop"/>.</summary>
    private bool Infix(string? stop, out int precedence)
    {
        precedence = 0;
        return !(stop is not null && cursor.Current.Is(stop)) && operators.TryInfix(cursor.Current, out precedence);
    }

    private Expression ParsePostfix(string? stop)
    {
        var expression = ParsePrimary(stop);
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
            var dot = cursor.Take();
            var name = cursor.ExpectName(Expectations.FieldName);
            return new FieldExpression(File, expression, dot, name, ParseMethodArguments());
        }

        if (cursor.Current.Is(OpenBracket))
        {
            return new IndexExpression(File, expression, cursor.Take(), Parse(), cursor.Expect(CloseBracket));
        }

        if (cursor.Current.Is(OpenParen))
        {
            return new CallExpression(File, expression, cursor.Take(), ParseElements(CloseParen), cursor.Expect(CloseParen));
        }

        return paths.AtCoercion ? ParseCoercion(expression) : null;
    }

    /// <summary>
    /// The `&lt;…&gt;` after a method's name, read as the type arguments its call writes when a call's `(` follows the
    /// `&gt;`, as `cut&lt;3&gt;` of `s.cut&lt;3&gt;()`; any other `&lt;` is a comparison.
    /// </summary>
    private TypeArguments? ParseMethodArguments() =>
        cursor.Current.Is(Less) && ArgumentsEnd(0) is { } end && cursor.PeekClosing(end).Is(OpenParen) ? types.ParseArguments() : null;

    private CoercionExpression ParseCoercion(Expression value) =>
        new(File, value, cursor.Take(), types.ParseType(), cursor.ExpectClosing());

    /// <summary>`trait`, the witness an operator's body calls its trait's method on, as in `trait.add(a, b)`.</summary>
    private NameExpression ParseWitness() => new(File, cursor.Take());

    /// <summary>`if c { … }`, then no `else`, or `else` and a block, or a block without braces of the next `if`.</summary>
    private IfExpression ParseIf(string? stop)
    {
        var ifWord = cursor.Take();
        var condition = Parse(stop);
        var then = ParseBlock();
        var elseWord = cursor.Current.Is(Else) ? cursor.Take() : null;
        var otherwise = elseWord is null ? null : cursor.Current.Is(If) ? Block.Braceless(ParseIf(stop)) : ParseBlock();
        return new IfExpression(File, ifWord, condition, then, elseWord, otherwise);
    }

    /// <summary>
    /// `match subject { | pattern =&gt; body … }`, one arm or more, each opened by `|`, and each pattern may be followed by
    /// a test of a type parameter, as in `| Some(t) where T is Area =&gt;`. <paramref name="mut"/> is the `mut` of a
    /// `mut match`, which the block read before it, or null.
    /// </summary>
    private MatchExpression ParseMatch(string? stop, Token? mut)
    {
        var matchWord = cursor.Take();
        var subject = Parse(stop);
        var open = cursor.Expect(OpenBrace);
        var arms = new List<MatchArm>();
        do
        {
            arms.Add(new MatchArm(File, cursor.Expect(Bar), ParsePattern(), types.ParseWhere(), cursor.Expect(Yields), ParseArm()));
        }
        while (!cursor.Current.Is(CloseBrace));

        return new MatchExpression(File, mut, matchWord, subject, open, arms, cursor.Expect(CloseBrace));
    }

    /// <summary>
    /// `0`, `'a'`, `true` or `false`, `Some(p)`, `Some { a, b: p }`, a variant by its path, as `Shape::Circle { r }` or
    /// `Option&lt;Int&gt;::None`, a bare name, `None` or `_`, or a binding with its type, `n: Int` or `sq: Square`. A
    /// pattern <paramref name="nested"/> inside another reads a bare name as the binding of the value there, as `v` in
    /// `Some(v)`, and joins no names after it.
    /// </summary>
    private MatchPattern ParsePattern(bool nested = false)
    {
        if (StartsInteger())
        {
            return new MatchPattern(File, ParseInteger(), null, null, null);
        }

        if (cursor.Current.Kind == TokenKind.Char)
        {
            return new MatchPattern(File, ParseChar(), null, null, null);
        }

        if (cursor.Current.Is(True) || cursor.Current.Is(False))
        {
            return new MatchPattern(File, ParseBool(), null, null, null);
        }

        var path = ParseSegments(Expectations.Pattern, cases: true);
        var values = ParsePatternValues();
        if (values is not null)
        {
            return Case(path, values);
        }

        var name = PathSegment.Bare(path);
        if (name is null)
        {
            return Case(path, null);
        }

        if (nested)
        {
            return Binding(name, cursor.TakeIf(Colon));
        }

        if (cursor.Current.Is(Colon))
        {
            return Binding(name, cursor.Take());
        }

        return Case(path, null);
    }

    /// <summary>The name <paramref name="name"/> read as a binding: with its type when a <paramref name="colon"/> was taken.</summary>
    private MatchPattern Binding(Token name, Token? colon)
    {
        var type = colon is null ? null : types.ParseType();
        return new MatchPattern(File, null, null, null, new Parameter(File, null, name, colon, type, null), binds: true);
    }

    /// <summary>The patterns after a variant's or a record's name, `(p)` or `{ a, b: p }`, or null where none follow.</summary>
    private PatternList? ParsePatternValues()
    {
        if (cursor.Current.Is(OpenParen))
        {
            return ParseValues(CloseParen, ParseValue);
        }

        if (cursor.Current.Is(OpenBrace))
        {
            return ParseValues(CloseBrace, ParseField);
        }

        return null;
    }

    /// <summary>The patterns after a variant's or a record's name, from its `(` or `{` to <paramref name="close"/>, each read by <paramref name="read"/>.</summary>
    private PatternList ParseValues(string close, Func<PatternField> read) =>
        new(File, cursor.Take(), cursor.Separated(read), cursor.Expect(close));

    /// <summary>The pattern of a variant's one value, as `v` or `Circle { r }` in `Some(…)`.</summary>
    private PatternField ParseValue() => new(File, null, null, ParsePattern(nested: true), cursor.TakeIf(Comma));

    /// <summary>`a: p`, a field and the pattern it matches, or `a` alone, which binds the field by its name.</summary>
    private PatternField ParseField()
    {
        var name = cursor.ExpectName(Expectations.FieldName);
        if (cursor.Current.Is(Colon))
        {
            var colon = cursor.Take();
            return new PatternField(File, name, colon, ParsePattern(nested: true), cursor.TakeIf(Comma));
        }

        var binding = new MatchPattern(File, null, null, null, new Parameter(File, null, name, null, null, null), binds: true);
        return new PatternField(File, name, null, binding, cursor.TakeIf(Comma));
    }

    /// <summary>
    /// A variant or a member named by <paramref name="path"/>, with the <paramref name="values"/> it binds: bare when it
    /// is one name, which may join more after `and` or `or`, as the traits `Area and Sides`.
    /// </summary>
    private MatchPattern Case(List<PathSegment> path, PatternList? values)
    {
        if (values is not null || PathSegment.Bare(path) is not { } name)
        {
            return new MatchPattern(File, null, path, values, null);
        }

        var joined = new List<JoinedName>();
        while (cursor.Current.Is(And) || cursor.Current.Is(Or))
        {
            joined.Add(new JoinedName(File, cursor.Take(), cursor.ExpectName(Expectations.TypeName)));
        }

        return new MatchPattern(File, null, null, null, new Parameter(File, null, name, null, null, null), joined);
    }

    /// <summary>
    /// The body of a match arm: a block, or without braces one expression, or one write, as in
    /// `| 0 =&gt; mut evens with evens + 1`, which the next arm's `|` ends without a `;`.
    /// </summary>
    private Block ParseArm()
    {
        if (cursor.Current.Is(OpenBrace))
        {
            return ParseBlock();
        }

        if (cursor.Current.Is(Mut))
        {
            return Block.Braceless(ParseWrite(Bar));
        }

        var expression = Parse(Bar);
        return cursor.Current.Is(EqualsSign) ? Block.Braceless(Written(null, expression, Bar)) : Block.Braceless(Unwritten(expression));
    }

    private Expression ParsePrimary(string? stop) =>
        StartsLambda(stop) ? ParseLambda(stop)
        : StartsNumber() ? ParseNumber()
        : Primaries.FirstOrDefault(primary => primary.Opens(cursor.Current)).Read?.Invoke(this, stop)
        ?? throw cursor.Unexpected(Expectations.Expression);

    /// <summary>Whether `=&gt;` follows a name or a parenthesized list here, which opens a lambda outside a comprehension's head.</summary>
    private bool StartsLambda(string? stop)
    {
        var after = TokenCursor.IsName(cursor.Current) ? 1
            : cursor.Current.Is(OpenParen) ? cursor.Matching(0, OpenParen, CloseParen)
            : 0;
        return stop != Yields && after > 0 && cursor.Peek(after).Is(Yields);
    }

    /// <summary>
    /// `n =&gt; body`, or `(a: Arc, b) =&gt; body`, whose parameters may leave out their types. A body without braces is
    /// one expression without a pipe, since `|&gt;` binds looser than `=&gt;`.
    /// </summary>
    private LambdaExpression ParseLambda(string? stop)
    {
        var list = cursor.Current.Is(OpenParen)
            ? types.ParseParameters(OpenParen, CloseParen, Expectations.BindingName, typed: false, empty: true)
            : null;
        var bare = list is null ? new Parameter(File, null, cursor.Take(), null, null, null) : null;
        var arrow = cursor.Expect(Yields);
        var body = cursor.Current.Is(OpenBrace) ? ParseBlock() : Block.Braceless(ParseBinary(0, stop));
        return new LambdaExpression(File, list, bare, arrow, body);
    }

    /// <summary>The body after `=&gt;` of a comprehension: a block, or one expression without braces.</summary>
    private Block ParseBody() => cursor.Current.Is(OpenBrace) ? ParseBlock() : Block.Braceless(Parse());

    /// <summary>`5`, or `-5`, the literal minus five, read where <see cref="StartsInteger"/> holds.</summary>
    private IntegerExpression ParseInteger() => new(File, cursor.TakeIf(Minus), cursor.Take());

    /// <summary>
    /// A number literal, read where <see cref="StartsNumber"/> holds: an integer, `12`, a fractional one, `2.5`, or a
    /// marked one, `12%`, `$12.99` or `EUR23.44`, its body glued to a prefix before it, a suffix after it, or both; each
    /// negative after a `-`, as `-2.5`.
    /// </summary>
    private Expression ParseNumber()
    {
        var sign = cursor.TakeIf(Minus);
        var prefix = cursor.Current.Kind == TokenKind.Marker ? cursor.Take() : null;
        var body = cursor.Take();
        var suffix = Glued(TokenKind.Marker) ? cursor.Take() : null;
        if (prefix is not null || suffix is not null)
        {
            return new MarkedExpression(File, sign, prefix, body, suffix);
        }

        if (body.Kind == TokenKind.Fraction)
        {
            return new FractionExpression(File, sign, body);
        }

        return new IntegerExpression(File, sign, body);
    }

    /// <summary>Whether a token of <paramref name="kind"/> stands here with no trivia before it, glued to the token before.</summary>
    private bool Glued(TokenKind kind) => cursor.Current.Kind == kind && cursor.Current.LeadingTrivia.Length == 0;

    /// <summary>Whether an integer literal starts here, for an operand and a pattern alike.</summary>
    private bool StartsInteger() => Starts(TokenKind.Integer);

    /// <summary>
    /// Whether a number literal starts here, an integer or a fractional one, marked or not, which an operand may be: a
    /// prefix starts a marked one.
    /// </summary>
    private bool StartsNumber() => StartsInteger() || Starts(TokenKind.Fraction) || Starts(TokenKind.Marker);

    /// <summary>
    /// Whether a literal of <paramref name="kind"/> starts here: one, or a `-` right before one, which signs it rather
    /// than negating it. The one place that decides it.
    /// </summary>
    private bool Starts(TokenKind kind) => cursor.Current.Kind == kind || cursor.Current.Is(Minus) && cursor.Peek(1).Kind == kind;

    private StringExpression ParseString() => new(File, cursor.Take());

    private CharExpression ParseChar() => new(File, cursor.Take());

    private BoolExpression ParseBool() => new(File, cursor.Take());

    /// <summary>
    /// A path, or a name when it is one bare segment, or a record literal when `{ field:` follows either, or the read of
    /// a field of a module's mock, `StdioConsole::mock.lines`, when `::mock` follows a name: a mock is no value, so its
    /// field follows it.
    /// </summary>
    public Expression ParseNamed(string? stop = null)
    {
        var segments = ParseSegments(Expectations.PathName);
        if (paths.AtMock && PathSegment.Bare(segments) is { } module)
        {
            return new MockMember(File, module, cursor.Take(), cursor.Take(), cursor.Expect(Dot), cursor.ExpectName(Expectations.FieldName));
        }

        return StartsRecordLiteral() ? ParseRecord(segments, stop) : Named(segments);
    }

    /// <summary>
    /// The names of an effect a row names, `Log` or `console::Terminal`: names alone and never a type, so a `&lt;` after
    /// any of them is refused there. Nothing else may follow a row entry, so the `&lt;` is no comparison.
    /// </summary>
    public IReadOnlyList<EffectSegment> ParseEffectName()
    {
        return paths.Effect(EffectSegmentName);
    }

    /// <summary>One name of an effect a row names, which takes no type arguments.</summary>
    private Token EffectSegmentName()
    {
        var name = cursor.ExpectName(Expectations.PathName);
        if (cursor.Current.Is(Less))
        {
            throw cursor.Refuse(cursor.Current.Span,
                $"a row names an effect, never a type, so `{name.Text}` takes no type arguments",
                $"Name the effect alone, as in `effect {name.Text}`.",
                ErrorCodes.EffectRowTakesTypeArguments);
        }

        return name;
    }

    private Expression Named(List<PathSegment> segments) =>
        PathSegment.Bare(segments) is { } bare ? new NameExpression(File, bare) : new PathExpression(File, segments);

    /// <summary>
    /// The names of a path, `a::b`, each with its type arguments; the first is read as <paramref name="first"/>. A path
    /// that names <paramref name="cases"/>, after `is` or in a pattern, names a type, as `List&lt;i64, size: 8&gt;`,
    /// too.
    /// </summary>
    private List<PathSegment> ParseSegments(string first, bool cases = false) =>
        paths.Segments(first, () => ParseSegmentArguments(cases));

    /// <summary>
    /// The `&lt;…&gt;` after a path's name, read as its type arguments when `::`, `::&lt;`, `(` or a record literal's
    /// `{ field:` follows the `&gt;`, or always where a path names <paramref name="cases"/>, which no comparison reads.
    /// Comparisons never chain, so `a &lt; b &gt; c` can be nothing else; any other `&lt;` is a comparison.
    /// </summary>
    private TypeArguments? ParseSegmentArguments(bool cases) =>
        cursor.Current.Is(Less) && ArgumentsEnd(0) is { } end && (cases || ContinuesPath(end)) ? types.ParseArguments() : null;

    /// <summary>
    /// Whether a path goes on <paramref name="at"/> tokens ahead: a `::` and its next name, a coercion, a call's `(`, or a
    /// record literal's braces.
    /// </summary>
    private bool ContinuesPath(int at)
    {
        var next = cursor.PeekClosing(at);
        return PathReader.Continues(next) || next.Is(OpenParen) || StartsRecordLiteral(at);
    }

    /// <summary>
    /// One past the `&gt;` of the type arguments the `&lt;` <paramref name="open"/> tokens ahead opens, or null when
    /// the tokens there are no `&lt;A, 8&gt;`. It only peeks.
    /// </summary>
    private int? ArgumentsEnd(int open) => TokenCursor.SeparatedEnd(cursor.PeekClosing, open + 1, at => ArgumentEnd(at), Greater);

    /// <summary>
    /// One past the type argument <paramref name="at"/> tokens ahead, an integer size or a name, which a module may
    /// qualify, with arguments of its own, after the part it names when one is written, as `size: 3`, bare or through
    /// its trait, as `Foo::x: 3`, or null when none starts there.
    /// </summary>
    private int? ArgumentEnd(int at)
    {
        at = paths.PartStart(at);
        if (TokenCursor.IsName(cursor.PeekClosing(at)) && cursor.PeekClosing(at + 1).Is(Colon))
        {
            at += 2;
        }

        var argument = cursor.PeekClosing(at);
        if (argument.Kind == TokenKind.Integer)
        {
            return at + 1;
        }

        if (!TokenCursor.IsName(argument))
        {
            return null;
        }

        var name = paths.NameEnd(at);
        return cursor.PeekClosing(name + 1).Is(Less) ? ArgumentsEnd(name + 1) : name + 1;
    }

    private ParenExpression ParseParen() => new(File, cursor.Take(), Parse(), cursor.Expect(CloseParen));

    /// <summary>Whether the braces <paramref name="at"/> tokens ahead open a record literal.</summary>
    private bool StartsRecordLiteral(int at = 0) =>
        cursor.PeekClosing(at).Is(OpenBrace) && TokenCursor.IsName(cursor.PeekClosing(at + 1)) && cursor.PeekClosing(at + FieldColonAhead).Is(Colon);

    private RecordExpression ParseRecord(IReadOnlyList<PathSegment> name, string? stop) =>
        new(File, name, cursor.Take(), ParseFields(stop), cursor.Expect(CloseBrace));

    /// <summary>The `name: value` fields after the `{` of a config file's value, read as a record literal's are.</summary>
    public IReadOnlyList<FieldInit> Fields() => ParseFields(stop: null);

    /// <summary>The `name: value` fields after the `{` of a record literal or of a write's field list.</summary>
    private List<FieldInit> ParseFields(string? stop) => cursor.Separated(() => new FieldInit(File,
        cursor.ExpectName(Expectations.FieldName), cursor.Expect(Colon), Parse(stop), cursor.TakeIf(Comma)));

    /// <summary>
    /// A list literal, or a comprehension when `for` follows the `[`: `[for n in l if cond => value]`, whose filter
    /// is optional, and so are the braces around its body.
    /// </summary>
    private Expression ParseList()
    {
        var open = cursor.Take();
        if (!cursor.Current.Is(For))
        {
            return new ListExpression(File, open, ParseElements(CloseBracket), cursor.Expect(CloseBracket));
        }

        var head = ParseFor(Yields);
        var filter = cursor.Current.Is(If) ? new ComprehensionFilter(File, cursor.Take(), Parse(Yields)) : null;
        return new ComprehensionExpression(File, open, head, filter, cursor.Expect(Yields),
            ParseBody(), cursor.Expect(CloseBracket));
    }

    /// <summary>The elements of a list literal or the arguments of a call, none or more before <paramref name="close"/>.</summary>
    private List<ListElement> ParseElements(string close) =>
        cursor.Separated(() => new ListElement(File, Parse(), cursor.TakeIf(Comma)), close);

    /// <summary>A block: its statements, then the expression that ends it, if one does. No stop ends an expression in it.</summary>
    public Block ParseBlock()
    {
        var open = cursor.Expect(OpenBrace);
        var statements = new List<Statement>();
        Expression? tail = null;
        while (!cursor.Current.Is(CloseBrace) && tail is null)
        {
            if (cursor.Current.Is(Let))
            {
                statements.Add(ParseLet(typed: false));
            }
            else if (cursor.Current.Is(While))
            {
                statements.Add(ParseWhile());
            }
            else if (cursor.Current.Is(For))
            {
                statements.Add(new ForStatement(File, null, ParseFor(null), ParseBlock()));
            }
            else if (cursor.Current.Is(If))
            {
                tail = ParseBranching(statements, () => ParseIf(null), conditional => new IfStatement(File, conditional));
            }
            else if (cursor.Current.Is(Match))
            {
                tail = ParseBranching(statements, () => ParseMatch(null, mut: null), match => new MatchStatement(File, match));
            }
            else if (cursor.Current.Is(Mut) && cursor.Peek(1).Is(Match))
            {
                var mut = cursor.Take();
                tail = ParseBranching(statements, () => ParseMatch(null, mut), match => new MatchStatement(File, match));
            }
            else if (cursor.Current.Is(Mut) && cursor.Peek(1).Is(For))
            {
                statements.Add(new ForStatement(File, cursor.Take(), ParseFor(null), ParseBlock()));
            }
            else if (cursor.Current.Is(Mut))
            {
                statements.Add(StartsRegion() ? ParseRegion() : ParseWrite(null));
            }
            else
            {
                tail = ParseStatement(statements, Parse());
            }
        }

        return new Block(File, open, statements, tail, cursor.Expect(CloseBrace));
    }

    /// <summary>
    /// The statement <paramref name="expression"/>, read already, starts, added to <paramref name="statements"/>: a write
    /// `target = value`, or a call or a pipe and its `;`. Else the expression is the block's tail, which this answers.
    /// </summary>
    private Expression? ParseStatement(List<Statement> statements, Expression expression)
    {
        if (cursor.Current.Is(EqualsSign))
        {
            statements.Add(Written(null, expression, null));
            return null;
        }

        if (expression is CallExpression or PipeExpression && cursor.Current.Is(Semicolon))
        {
            statements.Add(new CallStatement(File, expression, cursor.Take()));
            return null;
        }

        return Unwritten(expression);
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

    /// <summary>
    /// `mut target with value`, or `mut target with { a: x, b: y }`; see <see cref="Written"/>. `mut if` is refused: no
    /// form of mutation is spelled so.
    /// </summary>
    private WriteStatement ParseWrite(string? stop)
    {
        if (cursor.Peek(1).Is(If))
        {
            throw cursor.Refuse(cursor.Current.Span,
                "there is no `mut if`: a region is `mut { … }`, a bound region `mut p { … }` or a loop `mut for`",
                "Put the `if` inside a region, as in `mut { if c { x = v; } }`, or write `mut x with v;` in its branches.",
                code: ErrorCodes.MutIf);
        }

        return Written(cursor.Take(), Parse(stop), stop);
    }

    /// <summary>
    /// The rest of a write of <paramref name="target"/>, read already: the `with` after <paramref name="mut"/>, or the
    /// `=` of `target = value` without one, then a value, or a field list, whose `{ name:` opens it as it opens a record
    /// literal. A `;` ends it in a block, where <paramref name="stop"/> is null, and the next arm's `|` in a match arm's
    /// body without braces.
    /// </summary>
    private WriteStatement Written(Token? mut, Expression target, string? stop)
    {
        var separator = mut is null ? cursor.Take() : cursor.ExpectWord(With);
        var fields = StartsRecordLiteral() ? new FieldUpdate(File, cursor.Take(), ParseFields(stop), cursor.Expect(CloseBrace)) : null;
        var value = fields is null ? Parse(stop) : null;
        return new(File, mut, target, separator, value, fields, stop is null ? cursor.Expect(Semicolon) : null);
    }

    /// <summary>Whether the `mut` here opens a region: `mut {`, or `mut p {`, which no write's target starts.</summary>
    private bool StartsRegion() => cursor.Peek(1).Is(OpenBrace) || TokenCursor.IsName(cursor.Peek(1)) && cursor.Peek(2).Is(OpenBrace);

    /// <summary>`mut { … }` or `mut p { … }`, an imperative region: a block whose statements, and those of every block it holds, may assign.</summary>
    private RegionStatement ParseRegion() =>
        new(File, cursor.Take(), cursor.Current.Is(OpenBrace) ? null : cursor.Take(), ParseBlock());

    /// <summary><paramref name="expression"/>, refused when a `with` follows it, which is a write in the old word order.</summary>
    private Expression Unwritten(Expression expression) => cursor.Current.Is(With)
        ? throw cursor.Refuse(cursor.Current.Span,
            "a write is spelled `mut target with value`, never `target with mut value`",
            "Write `mut` before the place, as in `mut xs[i] with v;`.", code: ErrorCodes.WriteWordOrder)
        : expression;

    /// <summary>
    /// `let mut? name: Type = value;`, in a block, where the type may be left out, `let p = 12%;`, so the binding takes
    /// its value's type, or as a field of a mock or an actor, which <paramref name="typed"/> writes its type.
    /// </summary>
    public LetStatement ParseLet(bool typed)
    {
        var let = cursor.Take();
        var mut = cursor.Current.Is(Mut) ? cursor.Take() : null;
        var name = cursor.ExpectName(Expectations.BindingName);
        var colon = typed ? cursor.Expect(Colon) : cursor.TakeIf(Colon);
        var type = colon is null ? null : types.ParseType();
        return new LetStatement(File, let, mut, name, colon, type, cursor.Expect(EqualsSign), Parse(), cursor.Expect(Semicolon));
    }

    /// <summary>`for n in l` or `for (n, i) in l`, the head of a `for` loop and of a comprehension.</summary>
    private ForClause ParseFor(string? stop)
    {
        var forWord = cursor.Take();
        var open = cursor.TakeIf(OpenParen);
        var value = new LoopVariable(File, cursor.ExpectName(Expectations.BindingName));
        var comma = open is null ? null : cursor.Expect(Comma);
        var index = comma is null ? null : new LoopVariable(File, cursor.ExpectName(Expectations.BindingName));
        var close = open is null ? null : cursor.Expect(CloseParen);
        return new ForClause(File, forWord, open, value, comma, index, close, cursor.ExpectWord(In), Parse(stop));
    }

    private WhileStatement ParseWhile()
    {
        var keyword = cursor.Take();
        if (!cursor.Current.Is(Less))
        {
            throw cursor.Refuse(keyword.Span,
                "a `while` loop must declare its iteration bound: `while<N>` — there is no unbounded loop; indefinite work is a scheduled actor",
                "Write the most iterations this loop may take, as in `while<16> n < 10 { ... }`.",
                code: ErrorCodes.UnboundedWhile);
        }

        var open = cursor.Take();
        var bound = ParseBound();
        return new WhileStatement(File, keyword, open, bound, cursor.Expect(Greater), Parse(),
            ParseBlock());
    }

    /// <summary>
    /// The N of `while&lt;N&gt;` and of `rec&lt;N&gt;`, the most passes or levels: an integer literal, or the name of a
    /// constant, bare as `steps` or through its module as `Life::steps`.
    /// </summary>
    public Expression ParseBound()
    {
        if (StartsInteger())
        {
            return ParseInteger();
        }

        return Named(ParseSegments(Expectations.Bound));
    }
}
