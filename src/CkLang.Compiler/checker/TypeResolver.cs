using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Turns a written type into a checked one: a declared record or data type, a scalar or an alias the stdlib declares, or
/// `List&lt;T, N&gt;` when the stdlib declares it, and `String&lt;N&gt;`, its name for `List&lt;byte, N&gt;`. An alias is transparent: `Int` is the `i64`
/// leaf, printed as `Int`.
/// </summary>
public sealed class TypeResolver(IReadOnlyDictionary<string, CkType> declared, StdlibTypes stdlib)
{
    private readonly HashSet<string> _expanding = new(StringComparer.Ordinal);

    public CkType Resolve(TypeRef type)
    {
        var name = type.Name.Text;
        var arguments = type.Arguments?.Arguments ?? [];
        if (arguments.Count == 0 && NamedOrAlias(name) is { } named)
        {
            return named;
        }

        if (name == ListType.StringName && stdlib.Newtype(name) is not null)
        {
            return ResolveString(type, arguments);
        }

        return name == ListType.ListName && stdlib.Newtype(name) is not null ? ResolveList(type, arguments) : throw Unknown(type);
    }

    /// <summary>
    /// The type, or null when it names a float leaf, which this compiler does not load. Any other type that does not
    /// resolve is an error, reported where it is written.
    /// </summary>
    public CkType? ResolveIfLoaded(TypeRef type) => stdlib.Unloaded(type.Name.Text) ? null : Resolve(type);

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

    /// <summary>Whether a type of this name is declared, a record or data type of the program or a type of the stdlib.</summary>
    public bool Declares(string name) => declared.ContainsKey(name) || stdlib.Declares(name);

    /// <summary>A type the stdlib must declare by name, such as `Int`, the type an integer literal takes.</summary>
    public CkType Required(string name, SourceFile where) =>
        NamedOrAlias(name) ?? throw new DiagnosticException(where.File, where.Module.Name.Span,
            $"no stdlib unit declares the type `{name}`", $"Declare `{name}` in Floor.ckh or Types.ck.",
            code: ErrorCodes.UnknownType);

    /// <summary>A declared record or data type or a Floor leaf by its name, else the alias of that name expanded, else null.</summary>
    private CkType? NamedOrAlias(string name) =>
        declared.GetValueOrDefault(name) ?? stdlib.Leaf(name) ?? (stdlib.Alias(name) is { } alias ? Expand(alias) : null);

    private CkType Expand(AliasDecl alias)
    {
        if (!_expanding.Add(alias.Name.Text))
        {
            throw new DiagnosticException(alias.File, alias.Name.Span, $"the alias `{alias.Name.Text}` names itself",
                "An alias names another type.");
        }

        try
        {
            var target = Resolve(alias.Target);
            return target is IntegerType integer ? integer with { Name = alias.Name.Text } : target;
        }
        finally
        {
            _expanding.Remove(alias.Name.Text);
        }
    }

    private CkType ResolveString(TypeRef type, IReadOnlyList<TypeArgument> arguments) => arguments switch
    {
        [{ Size: { } size }] => new ListType(Text(type), Capacity(type, size), ListType.StringName),
        [..] => throw Unknown(type),
    };

    /// <summary>The leaf a string holds, which Floor.ckh must declare.</summary>
    private CkType Text(TypeRef type) =>
        stdlib.Leaf(ListType.TextElement) ?? throw new DiagnosticException(type.File, type.Span,
            $"`{ListType.StringName}` holds `{ListType.TextElement}`, which no stdlib unit declares",
            $"Declare the leaf `{ListType.TextElement}` in Floor.ckh.", code: ErrorCodes.UnknownType);

    private CkType ResolveList(TypeRef type, IReadOnlyList<TypeArgument> arguments) => arguments switch
    {
        [{ Type: { } element }] => new ListType(Resolve(element), null),
        [{ Type: { } element }, { Size: { } size }] => new ListType(Resolve(element), Capacity(type, size)),
        [..] => throw Unknown(type),
    };

    private static int Capacity(TypeRef type, Token size) =>
        IntegerLiterals.TryReadSize(size, out var capacity)
            ? capacity
            : throw new DiagnosticException(type.File, size.Span, $"the capacity `{size.Text}` is not a positive size",
                "Write how many elements it may hold, a number from 1 up.");

    private static DiagnosticException Unknown(TypeRef type) =>
        new DiagnosticException(type.File, type.Span, $"the type `{type.File.Slice(type.Span)}` is not known here",
            "This compiler knows the integer leaves and Bool of Floor.ckh, the aliases of the stdlib, String<N>, List<T, N> and the records and data types you declare so far.",
            code: ErrorCodes.UnknownType);
}
