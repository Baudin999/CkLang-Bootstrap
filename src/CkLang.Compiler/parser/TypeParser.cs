using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;
using static CkLang.Compiler.Lexer.Syntax;

namespace CkLang.Compiler.Parser;

/// <summary>
/// Reads types: a name, or the modules and a name, `Todo::Task` or `Game::Net::Socket::Conn`, and its `&lt;…&gt;` arguments, each a type, an integer
/// size or a size computed from sizes, given by its position or named by its part, `size: n`, the type of a lambda, `Fn(Int) -&gt; Bool`, a type in parentheses, or a union of
/// these joined by `or`, `Int or NoPath`; the parameters that are names with their types; and the guards of a `where`,
/// which a function's signature and a match arm both write. The `::` that qualifies a type is read by the
/// <see cref="PathReader"/>, the one reader of `::`. A guard joins its own types with `or`, so each type it names is one
/// side, never a union. A computed size climbs the precedence the operator table declares, the one table an
/// expression climbs too.
/// </summary>
public sealed class TypeParser(TokenCursor cursor, PathReader paths, OperatorTable operators)
{
    /// <summary>A type wherever one is written: one side, or a union of sides joined by `or`.</summary>
    public TypeRef ParseType() => Union(ParseSide());

    /// <summary><paramref name="first"/>, the first side of a type, and each later side `or` joins to it, a union when one does.</summary>
    private TypeRef Union(TypeRef first)
    {
        if (!cursor.Current.Is(Or))
        {
            return first;
        }

        var later = new List<(Token Or, TypeRef Side)>();
        while (cursor.Current.Is(Or))
        {
            later.Add((cursor.Take(), ParseSide()));
        }

        return new UnionTypeRef(cursor.File, first, later);
    }

    /// <summary>One type no `or` joins: a type by its name, the type of a lambda, or a type in parentheses.</summary>
    private TypeRef ParseSide()
    {
        if (cursor.Current.Is(OpenParen))
        {
            return new GroupedTypeRef(cursor.File, cursor.Take(), ParseType(), cursor.Expect(CloseParen));
        }

        var name = cursor.ExpectName(Expectations.TypeName);
        if (name.Is(FnType) && cursor.Current.Is(OpenParen))
        {
            return new NamedTypeRef(cursor.File, name, null, ParseFnType());
        }

        var (through, member) = paths.QualifiedTypeName(name);
        return new NamedTypeRef(cursor.File, member, ParseArgumentsIfAny(), null, through);
    }

    private TypeArguments? ParseArgumentsIfAny() => cursor.Current.Is(Less) ? ParseArguments() : null;

    /// <summary>`(Int, Int) -&gt; Bool` after `Fn`: the type of each parameter, none or more, and the result's.</summary>
    private FnTypeSignature ParseFnType() =>
        new(cursor.File, cursor.Expect(OpenParen),
            cursor.Separated(() => new TypeArgument(cursor.File, null, null, null, null, ParseType(), cursor.TakeIf(Comma)), CloseParen),
            cursor.Expect(CloseParen), cursor.Expect(Arrow), ParseType());

    /// <summary>
    /// Parameters between <paramref name="open"/> and <paramref name="close"/>, one or more unless
    /// <paramref name="empty"/>; one that is not <paramref name="typed"/>, a generic one or a lambda's, may leave out
    /// its type.
    /// </summary>
    public ParameterList ParseParameters(string open, string close, string what, bool typed, bool empty = false) =>
        new(cursor.File, cursor.Expect(open), cursor.Separated(() => ParseParameter(what, typed), empty ? close : null),
            cursor.Expect(close));

    /// <summary>
    /// `&lt;T, size: Size, suffix: String = ""&gt;`, a declaration's generic parameters: each a type parameter, or a
    /// value parameter marked by its type, which may give its default, the value a type that leaves it out takes, where
    /// the declaration <paramref name="defaults"/>: a type's and a trait's do, a function's and an impl's, which no type
    /// is written with, do not.
    /// </summary>
    public ParameterList ParseGenerics(bool defaults) =>
        new(cursor.File, cursor.Expect(Less), cursor.Separated(() => ParseGeneric(defaults)), cursor.Expect(Greater));

    /// <summary>One generic parameter, `T`, `size: Size` or, where it <paramref name="defaults"/>, `suffix: String = ""`, and the comma after it.</summary>
    private Parameter ParseGeneric(bool defaults)
    {
        var name = cursor.ExpectName(Expectations.BindingName);
        var colon = cursor.TakeIf(Colon);
        if (colon is null)
        {
            return new Parameter(cursor.File, null, name, null, null, cursor.TakeIf(Comma));
        }

        var type = ParseType();
        var assign = defaults ? cursor.TakeIf(EqualsSign) : null;
        var fallback = assign is null ? null : ParseSize(0, bare: false);
        return new Parameter(cursor.File, null, name, colon, type, cursor.TakeIf(Comma), assign, fallback);
    }

    /// <summary>A function's parameters, between `(` and `)`, none or more, each typed, and each may be `mut a: T`.</summary>
    public ParameterList ParseFunctionParameters() =>
        new(cursor.File, cursor.Expect(OpenParen), cursor.Separated(ParseFunctionParameter, CloseParen), cursor.Expect(CloseParen));

    /// <summary>One parameter of a function, `a: T` or `mut a: T`.</summary>
    private Parameter ParseFunctionParameter()
    {
        var mut = cursor.Current.Is(Mut) ? cursor.Take() : null;
        return ParseParameter(mut, Expectations.BindingName, typed: true);
    }

    /// <summary>One parameter, `a: T`, named as <paramref name="what"/> says, its type written when <paramref name="typed"/>, and the comma after it.</summary>
    public Parameter ParseParameter(string what, bool typed) => ParseParameter(null, what, typed);

    /// <summary>One parameter, as <see cref="ParseParameter(string, bool)"/> reads it, after <paramref name="mut"/>, its `mut` or null.</summary>
    private Parameter ParseParameter(Token? mut, string what, bool typed)
    {
        var name = cursor.ExpectName(what);
        var colon = typed ? cursor.Expect(Colon) : cursor.TakeIf(Colon);
        return new Parameter(cursor.File, mut, name, colon, colon is null ? null : ParseType(), cursor.TakeIf(Comma));
    }

    /// <summary>
    /// A `where` clause, `where T is i8 or i16, U is Foo` or `where q >= p and q - p <= 18`, when one follows; else null.
    /// Each item is a guard, which a name and `is` start, or a bound.
    /// </summary>
    public WhereClause? ParseWhere() => cursor.Current.Is(Where) ? new WhereClause(cursor.File, cursor.Take(), cursor.Separated(ParseWhereItem)) : null;

    /// <summary>One item of a `where`: a guard, which a name and `is` start, else a bound.</summary>
    private ISeparated ParseWhereItem()
    {
        if (TokenCursor.IsName(cursor.Current) && cursor.Peek(1).Is(Is))
        {
            return ParseGuard();
        }

        return ParseBound();
    }

    /// <summary>`q >= p and q - p <= 18`: comparisons of sizes joined by `and`, and the comma after them.</summary>
    private Bound ParseBound()
    {
        var first = ParseComparison();
        var joined = new List<(Token And, Comparison Comparison)>();
        while (cursor.Current.Is(And))
        {
            joined.Add((cursor.Take(), ParseComparison()));
        }

        return new Bound(cursor.File, first, joined, cursor.TakeIf(Comma));
    }

    /// <summary>`q - p <= 18`: two sizes, whose names are bare, and the comparison between them.</summary>
    private Comparison ParseComparison()
    {
        var left = ParseSize(0, bare: true);
        var glyph = new List<Token>();
        while (Compares(cursor.Current))
        {
            var apart = glyph.Count > 0 && cursor.Current.LeadingTrivia.Length > 0;
            if (apart)
            {
                break;
            }

            glyph.Add(cursor.Take());
        }

        if (glyph.Count == 0)
        {
            throw cursor.Unexpected(Expectations.Comparison);
        }

        return new Comparison(cursor.File, left, glyph, ParseSize(0, bare: true));
    }

    /// <summary>Whether <paramref name="token"/> is punctuation a comparison is written with: `<`, `>`, `=` or `!`, alone or joined.</summary>
    private static bool Compares(Token token) => token.Kind == TokenKind.Punctuation && token.Text.All(glyph => "<>=!".Contains(glyph));

    /// <summary>`T is i8 or i16` or `T is Area and Sides`, one guard of a `where`, and the comma after it.</summary>
    private Guard ParseGuard()
    {
        var name = cursor.ExpectName(Expectations.TypeName);
        var isWord = cursor.ExpectWord(Is);
        var types = new List<(Token? Joiner, TypeRef Type)> { (null, ParseSide()) };
        while (cursor.Current.Is(Or) || cursor.Current.Is(And))
        {
            types.Add((cursor.Take(), ParseSide()));
        }

        return new Guard(cursor.File, name, isWord, types, cursor.TakeIf(Comma));
    }

    /// <summary>
    /// `&lt;A, 8, a + b&gt;` or `&lt;head: h, tail: t + 8&gt;`: type arguments, each a type, an integer size or a size
    /// computed from sizes, given by its position or named by its part. A part says where its argument goes, so every
    /// argument given by its position comes before the first named one.
    /// </summary>
    public TypeArguments ParseArguments()
    {
        var open = cursor.Expect(Less);
        var arguments = cursor.Separated(ParseArgument);
        var named = false;
        foreach (var argument in arguments)
        {
            if (argument.Part is not null)
            {
                named = true;
                continue;
            }

            if (named)
            {
                throw cursor.Refuse(argument.Value.Span, "a type argument given by its position follows one named by its part",
                    "Give the arguments by their position first, then name the rest by their parts, as in `Buffer<8, tail: t>`.",
                    ErrorCodes.PositionAfterPart);
            }
        }

        return new TypeArguments(cursor.File, open, arguments, cursor.ExpectClosing());
    }

    /// <summary>
    /// One type argument, named by its part, `size: n`, when a name and a colon start it, or by a part written through
    /// its trait, `Foo::x: n`, and the comma after it.
    /// </summary>
    private TypeArgument ParseArgument()
    {
        if (paths.PartTrait() is var (trait, separator))
        {
            return ParsePart(trait, separator);
        }

        if (TokenCursor.IsName(cursor.Current) && cursor.Peek(1).Is(Colon))
        {
            return ParsePart(null, null);
        }

        return new TypeArgument(cursor.File, null, null, null, null, ParseSize(0, bare: false), cursor.TakeIf(Comma));
    }

    /// <summary>
    /// `bar: 3` of `impl Foo&lt;Point&gt; { bar: 3 }`, the value an impl fixes for a field of its trait, read as a type
    /// argument named by its part is, and the comma after it, when one follows.
    /// </summary>
    public TypeArgument ParsePart() => ParsePart(null, null);

    private TypeArgument ParsePart(Token? trait, Token? separator) =>
        new(cursor.File, trait, separator, cursor.ExpectName(Expectations.FieldName), cursor.Expect(Colon), ParseSize(0, bare: false), cursor.TakeIf(Comma));

    /// <summary>`A, B&lt;C&gt;`: one type or more, each with the comma after it.</summary>
    public IReadOnlyList<TypeArgument> ParseTypeList() =>
        cursor.Separated(() => new TypeArgument(cursor.File, null, null, null, null, ParseType(), cursor.TakeIf(Comma)));

    /// <summary>
    /// One type argument whose operators bind at least as tightly as <paramref name="minimum"/>: a type, an integer
    /// size, or sizes joined by `+`, `-` or `*`, as `64 - n` or `w * h + 1`. It climbs the precedence the operator table
    /// declares, as an expression does, so two operators of one precedence in a row group left to right and parentheses group otherwise.
    /// A <paramref name="bare"/> name takes no arguments: in a bound a `<` after it compares.
    /// </summary>
    private ArgumentRef ParseSize(int minimum, bool bare)
    {
        var left = ParseOperand(bare);
        while (Joins(out var precedence) && precedence >= minimum)
        {
            var applied = cursor.Take();
            var right = ParseSize(precedence + 1, bare);
            if (Joins(out var next) && next == precedence)
            {
                operators.HoldChain(cursor, applied);
            }

            left = new SizeOperationRef(cursor.File, left, applied, right);
        }

        return left;
    }

    /// <summary>Whether the current token joins two sizes, `+`, `-` or `*`, at the <paramref name="precedence"/> the operator table declares.</summary>
    private bool Joins(out int precedence)
    {
        precedence = 0;
        var joining = cursor.Current.Is(Plus) || cursor.Current.Is(Minus) || cursor.Current.Is(Times);
        if (!joining)
        {
            return false;
        }

        return operators.TryInfix(cursor.Current, out precedence);
    }

    /// <summary>
    /// One size of a type argument, or the type it is: an integer, a text, a size or a type in parentheses, or a type.
    /// Sizes have no division, so a `/` after it is refused.
    /// </summary>
    private ArgumentRef ParseOperand(bool bare)
    {
        ArgumentRef operand;
        if (cursor.Current.Kind == TokenKind.Integer)
        {
            operand = new SizeRef(cursor.File, cursor.Take());
        }
        else if (cursor.Current.Kind == TokenKind.String)
        {
            operand = new TextRef(cursor.File, cursor.Take());
        }
        else if (cursor.Current.Is(OpenParen))
        {
            operand = ParseGroup(bare);
        }
        else if (bare)
        {
            operand = new NamedTypeRef(cursor.File, cursor.ExpectName(Expectations.TypeName), null);
        }
        else
        {
            operand = ParseType();
        }

        if (cursor.Current.Is(Divide))
        {
            throw cursor.Refuse(cursor.Current.Span, "`/` divides a size, and sizes have no division",
                "A size is a natural number, and a quotient would round: write the size the type takes, or multiply, as `w * h`.",
                ErrorCodes.SizeDivision);
        }

        return operand;
    }

    /// <summary>`(n + 1)`, a size in parentheses, or `(A or B)`, a type in parentheses, which a later `or` may join.</summary>
    private ArgumentRef ParseGroup(bool bare)
    {
        var open = cursor.Take();
        var inner = ParseSize(0, bare);
        var close = cursor.Expect(CloseParen);
        if (inner is TypeRef type)
        {
            return Union(new GroupedTypeRef(cursor.File, open, type, close));
        }

        return new GroupedSizeRef(cursor.File, open, inner, close);
    }
}
