using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;
using static CkLang.Compiler.Lexer.Syntax;

namespace CkLang.Compiler.Parser;

/// <summary>Reads types: a name and its `&lt;…&gt;` arguments, each a type or an integer size.</summary>
public sealed class TypeParser(TokenCursor cursor)
{
    public TypeRef ParseType()
    {
        var name = cursor.ExpectName(Expectations.TypeName);
        return new TypeRef(cursor.File, name, cursor.Current.Is(Less) ? ParseArguments() : null);
    }

    /// <summary>
    /// The target of `::`. Its `&lt;…&gt;` is read as type arguments only when the token after the closing `&gt;`
    /// cannot begin an expression (tests/cktest_parked/bounded_coercion_needs_grouping.cktest), so `n::Int &lt; 5` stays a comparison.
    /// </summary>
    public TypeRef ParseCoercionTarget()
    {
        var name = cursor.ExpectName(Expectations.TypeName);
        if (!cursor.Current.Is(Less))
        {
            return new TypeRef(cursor.File, name, null);
        }

        var mark = cursor.Mark;
        try
        {
            var arguments = ParseArguments();
            if (!ExpressionParser.Begins(cursor.Current))
            {
                return new TypeRef(cursor.File, name, arguments);
            }
        }
        catch (DiagnosticException)
        {
            // Not type arguments after all: the `<` is a comparison, read from the mark again.
        }

        cursor.Reset(mark);
        return new TypeRef(cursor.File, name, null);
    }

    /// <summary>`&lt;A, 8&gt;`: type arguments, each a type or an integer size.</summary>
    public TypeArguments ParseArguments() =>
        new(cursor.File, cursor.Expect(Less), cursor.Separated(() => ParseArgument()), cursor.Expect(Greater));

    /// <summary>`A, B&lt;C&gt;`: one type or more, each with the comma after it.</summary>
    public IReadOnlyList<TypeArgument> ParseTypeList() =>
        cursor.Separated(() => new TypeArgument(cursor.File, ParseType(), null, cursor.TakeIf(Comma)));

    private TypeArgument ParseArgument() =>
        cursor.Current.Kind == TokenKind.Integer
            ? new TypeArgument(cursor.File, null, cursor.Take(), cursor.TakeIf(Comma))
            : new TypeArgument(cursor.File, ParseType(), null, cursor.TakeIf(Comma));
}
