using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;
using static CkLang.Compiler.Lexer.Syntax;

namespace CkLang.Compiler.Parser;

/// <summary>
/// Reads types: a name and its `&lt;…&gt;` arguments, each a type or an integer size, or the type of a lambda,
/// `Fn(Int) -&gt; Bool`; and the parameters that are names with their types.
/// </summary>
public sealed class TypeParser(TokenCursor cursor)
{
    public TypeRef ParseType()
    {
        var name = cursor.ExpectName(Expectations.TypeName);
        return name.Is(FnType) && cursor.Current.Is(OpenParen)
            ? new TypeRef(cursor.File, name, null, ParseFnType())
            : new TypeRef(cursor.File, name, cursor.Current.Is(Less) ? ParseArguments() : null);
    }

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

    /// <summary>`&lt;A, 8&gt;`: type arguments, each a type or an integer size.</summary>
    public TypeArguments ParseArguments() =>
        new(cursor.File, cursor.Expect(Less), cursor.Separated(() => ParseArgument()), cursor.ExpectClosing());

    /// <summary>`A, B&lt;C&gt;`: one type or more, each with the comma after it.</summary>
    public IReadOnlyList<TypeArgument> ParseTypeList() =>
        cursor.Separated(() => new TypeArgument(cursor.File, ParseType(), null, cursor.TakeIf(Comma)));

    private TypeArgument ParseArgument() =>
        cursor.Current.Kind == TokenKind.Integer
            ? new TypeArgument(cursor.File, null, cursor.Take(), cursor.TakeIf(Comma))
            : new TypeArgument(cursor.File, ParseType(), null, cursor.TakeIf(Comma));
}
