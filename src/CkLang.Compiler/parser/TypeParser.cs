using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;
using static CkLang.Compiler.Lexer.Syntax;

namespace CkLang.Compiler.Parser;

/// <summary>
/// Reads types: a name, or a module and a name, `Todo::Task`, and its `&lt;…&gt;` arguments, each a type or an integer
/// size, the type of a lambda, `Fn(Int) -&gt; Bool`, a type in parentheses, or a union of these joined by `or`,
/// `Int or NoPath`; the parameters that are names with their types; and the guards of a `where`, which a function's
/// signature and a match arm both write. The `::` that qualifies a type is read by the <see cref="PathReader"/>, the one
/// reader of `::`. A guard joins its own types with `or`, so each type it names is one side, never a union.
/// </summary>
public sealed class TypeParser(TokenCursor cursor, PathReader paths)
{
    /// <summary>A type wherever one is written: one side, or a union of sides joined by `or`.</summary>
    public TypeRef ParseType()
    {
        var first = ParseSide();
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

        if (paths.QualifiedTypeName() is var (separator, member))
        {
            return new NamedTypeRef(cursor.File, member, ParseArgumentsIfAny(), null, name, separator);
        }

        return new NamedTypeRef(cursor.File, name, ParseArgumentsIfAny());
    }

    private TypeArguments? ParseArgumentsIfAny() => cursor.Current.Is(Less) ? ParseArguments() : null;

    /// <summary>`(Int, Int) -&gt; Bool` after `Fn`: the type of each parameter, none or more, and the result's.</summary>
    private FnTypeSignature ParseFnType() =>
        new(cursor.File, cursor.Expect(OpenParen),
            cursor.Separated(() => new TypeArgument(cursor.File, ParseType(), null, cursor.TakeIf(Comma)), CloseParen),
            cursor.Expect(CloseParen), cursor.Expect(Arrow), ParseType());

    /// <summary>
    /// Parameters between <paramref name="open"/> and <paramref name="close"/>, one or more unless
    /// <paramref name="empty"/>; one that is not <paramref name="typed"/>, a generic one or a lambda's, may leave out
    /// its type.
    /// </summary>
    public ParameterList ParseParameters(string open, string close, string what, bool typed, bool empty = false) =>
        new(cursor.File, cursor.Expect(open), cursor.Separated(() => ParseParameter(what, typed), empty ? close : null),
            cursor.Expect(close));

    private Parameter ParseParameter(string what, bool typed)
    {
        var name = cursor.ExpectName(what);
        var colon = typed ? cursor.Expect(Colon) : cursor.TakeIf(Colon);
        return new Parameter(cursor.File, name, colon, colon is null ? null : ParseType(), cursor.TakeIf(Comma));
    }

    /// <summary>A `where` clause, `where T is i8 or i16, U is Foo`, when one follows; else null.</summary>
    public WhereClause? ParseWhere() => cursor.Current.Is(Where) ? new WhereClause(cursor.File, cursor.Take(), cursor.Separated(ParseGuard)) : null;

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

    /// <summary>`&lt;A, 8, a + b&gt;`: type arguments, each a type, an integer size or a size computed from numbers.</summary>
    public TypeArguments ParseArguments() =>
        new(cursor.File, cursor.Expect(Less), cursor.Separated(() => ParseArgument()), cursor.ExpectClosing());

    /// <summary>`A, B&lt;C&gt;`: one type or more, each with the comma after it.</summary>
    public IReadOnlyList<TypeArgument> ParseTypeList() =>
        cursor.Separated(() => new TypeArgument(cursor.File, ParseType(), null, cursor.TakeIf(Comma)));

    /// <summary>
    /// One type argument: an integer size, a type, or numbers joined by `+`, `-` or `*`, as `64 - n` or `w * h`, each
    /// an integer or a name, read as written; the HIR gives them their precedence. Sizes have no division, so `/` is
    /// refused.
    /// </summary>
    private TypeArgument ParseArgument()
    {
        var first = ParseOperand();
        var applied = new List<(Token Operator, TypeArgument Operand)>();
        while (cursor.Current.Is(Plus) || cursor.Current.Is(Minus) || cursor.Current.Is(Times))
        {
            applied.Add((cursor.Take(), ParseOperand()));
        }

        if (cursor.Current.Is(Divide))
        {
            throw cursor.Refuse(cursor.Current.Span, "`/` divides a size, and sizes have no division",
                "A size is a natural number, and a quotient would round: write the size the type takes, or multiply, as `w * h`.",
                ErrorCodes.SizeDivision);
        }

        return new TypeArgument(cursor.File, first.Type, first.Size, cursor.TakeIf(Comma), applied);
    }

    /// <summary>One number of a type argument, or the type it is: an integer size, or a type.</summary>
    private TypeArgument ParseOperand()
    {
        if (cursor.Current.Kind == TokenKind.Integer)
        {
            return new TypeArgument(cursor.File, null, cursor.Take(), null);
        }

        return new TypeArgument(cursor.File, ParseType(), null, null);
    }
}
