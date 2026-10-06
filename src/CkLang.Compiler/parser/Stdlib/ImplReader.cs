using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;
using static CkLang.Compiler.Lexer.Syntax;

namespace CkLang.Compiler.Parser;

/// <summary>
/// Reads `impl Trait&lt;T, …&gt; { fn m(a: T, …) -> R = Floor::leaf::&lt;T&gt;(a, …) … }`. An impl whose head is not
/// a trait over plain types, a generic `impl&lt;T&gt;` or one over a computed size, is stepped over. So is any method
/// body that is not one Floor leaf over plain names: the method keeps its signature and has no leaf.
/// </summary>
public sealed class ImplReader(TokenCursor cursor, TypeParser types)
{
    public StdlibItem? Read()
    {
        cursor.Take();
        var head = TryRead(() =>
        {
            var trait = types.ParseType();
            cursor.Expect(OpenBrace);
            return trait;
        });
        if (head?.Arguments?.Arguments.Select(argument => argument.Type).ToList() is not { } arguments
            || arguments.Any(argument => argument is null))
        {
            Skimmer.ToItemEnd(cursor);
            return null;
        }

        var methods = new List<ImplMethod>();
        while (!cursor.Current.Is(CloseBrace) && cursor.Current.Kind != TokenKind.EndOfFile)
        {
            if (cursor.Current.Is(Fn) && ReadMethod() is { } method)
            {
                methods.Add(method);
            }

            Skimmer.ToMemberEnd(cursor);
        }

        cursor.Expect(CloseBrace);
        Skimmer.ToItemEnd(cursor);
        return new ImplDecl(cursor.File, head.Name, [.. arguments.OfType<TypeRef>()], methods);
    }

    private ImplMethod? ReadMethod()
    {
        cursor.Take();
        var name = cursor.ExpectName(Expectations.FunctionName);
        var signature = TryRead(ReadSignature);
        if (signature is null)
        {
            return null;
        }

        var leaf = cursor.TakeIf(EqualsSign) is not null ? TryRead(ReadLeafCall) : null;
        return new ImplMethod(name, signature.Value.Parameters, signature.Value.Returns, leaf);
    }

    private (IReadOnlyList<(Token Name, TypeRef Type)> Parameters, TypeRef Returns)? ReadSignature()
    {
        cursor.Expect(OpenParen);
        var parameters = new List<(Token Name, TypeRef Type)>();
        while (!cursor.Current.Is(CloseParen))
        {
            var parameter = cursor.ExpectName(Expectations.BindingName);
            cursor.Expect(Colon);
            parameters.Add((parameter, types.ParseType()));
            cursor.TakeIf(Comma);
        }

        cursor.Expect(CloseParen);
        cursor.Expect(Arrow);
        return (parameters, types.ParseType());
    }

    /// <summary>`Floor::leaf::&lt;T, …&gt;(a, …)`, and then the method ends; otherwise null.</summary>
    private LeafCall? ReadLeafCall()
    {
        cursor.ExpectWord(FloorModule);
        cursor.Expect(PathSeparator);
        var leaf = cursor.ExpectName(Expectations.FunctionName);
        cursor.Expect(PathSeparator);
        cursor.Expect(Less);
        var typeArguments = new List<TypeRef>();
        do
        {
            typeArguments.Add(types.ParseType());
        }
        while (cursor.TakeIf(Comma) is not null);

        cursor.Expect(Greater);
        cursor.Expect(OpenParen);
        var arguments = new List<Token>();
        while (!cursor.Current.Is(CloseParen))
        {
            arguments.Add(cursor.ExpectName(Expectations.BindingName));
            cursor.TakeIf(Comma);
        }

        cursor.Expect(CloseParen);
        return cursor.Current.Is(Fn) || cursor.Current.Is(CloseBrace) ? new LeafCall(leaf, typeArguments, arguments) : null;
    }

    /// <summary>
    /// Reads a form tentatively. When it is not the form, the reader returns to where it started and answers null,
    /// and the caller steps over it: this is how the reader takes only the declarations it needs.
    /// </summary>
    private T? TryRead<T>(Func<T?> read)
    {
        var mark = cursor.Mark;
        try
        {
            if (read() is { } form)
            {
                return form;
            }
        }
        catch (DiagnosticException)
        {
            // Not the form this reader takes; it is stepped over from the mark.
        }

        cursor.Reset(mark);
        return default;
    }
}
