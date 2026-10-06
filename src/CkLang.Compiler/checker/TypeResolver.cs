using System.Globalization;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>Turns a written type into a checked one: a built-in, `String&lt;N&gt;`, `List&lt;T, N&gt;` or a declared record.</summary>
public sealed class TypeResolver(IReadOnlySet<string> records)
{
    private static readonly IReadOnlyDictionary<string, CkType> Scalars = new Dictionary<string, CkType>(StringComparer.Ordinal)
    {
        [IntegerType.IntName] = IntegerType.Int,
        [IntegerType.I8Name] = IntegerType.I8,
        [BoolType.BoolName] = BoolType.Bool,
    };

    public CkType Resolve(TypeRef type)
    {
        var name = type.Name.Text;
        var arguments = type.Arguments?.Arguments ?? [];
        if (arguments.Count == 0 && records.Contains(name))
        {
            return new RecordType(name);
        }

        if (arguments.Count == 0 && Scalars.TryGetValue(name, out var scalar))
        {
            return scalar;
        }

        if (name == StringType.StringName)
        {
            return ResolveString(type, arguments);
        }

        return name == ListType.ListName ? ResolveList(type, arguments) : throw Unknown(type);
    }

    /// <summary>A type a `let` or a record field stores, which must carry every list's capacity.</summary>
    public CkType ResolveStored(TypeRef type)
    {
        var resolved = Resolve(type);
        return resolved is ListType { IsSized: false }
            ? throw new DiagnosticException(type.File, type.Span,
                $"`{resolved}` has no capacity, so it cannot be stored",
                "Write the most elements it may hold, as in `List<Int, 8>`.")
            : resolved;
    }

    private CkType ResolveString(TypeRef type, IReadOnlyList<TypeArgument> arguments) => arguments switch
    {
        [] => new StringType(StringType.DefaultCapacity),
        [{ Size: { } size }] => new StringType(Capacity(type, size)),
        [..] => throw Unknown(type),
    };

    private CkType ResolveList(TypeRef type, IReadOnlyList<TypeArgument> arguments) => arguments switch
    {
        [{ Type: { } element }] => new ListType(Resolve(element), null),
        [{ Type: { } element }, { Size: { } size }] => new ListType(Resolve(element), Capacity(type, size)),
        [..] => throw Unknown(type),
    };

    private static int Capacity(TypeRef type, Token size) =>
        int.TryParse(size.Text, NumberStyles.None, CultureInfo.InvariantCulture, out var capacity) && capacity > 0
            ? capacity
            : throw new DiagnosticException(type.File, size.Span, $"the capacity `{size.Text}` is not a positive size",
                "Write how many elements it may hold, a number from 1 up.");

    private static DiagnosticException Unknown(TypeRef type) =>
        new DiagnosticException(type.File, type.Span, ErrorCodes.UnknownType, $"the type `{type.File.Slice(type.Span)}` is not known here",
            "This compiler knows Int, i8, Bool, String<N>, List<T, N> and the records you declare so far.");
}
