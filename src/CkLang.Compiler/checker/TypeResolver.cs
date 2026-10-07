using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Turns a written type into a checked one: a declared record or data type, a scalar or an alias the stdlib declares, or
/// `List&lt;T, N&gt;` when the stdlib declares it, and `String&lt;N&gt;`, its name for `List&lt;byte, N&gt;`. An alias is transparent: `Int` is the `i64`
/// leaf, printed as `Int`. A generic data type at type arguments, `Option&lt;Int&gt;`, is a data type of its own, made
/// once per instantiation the first time it is written; inside it a type parameter names its argument. `Fn(Int) -&gt;
/// Bool`, the type of a lambda, is a function parameter's type alone.
/// </summary>
public sealed class TypeResolver
{
    private const string TypeArgumentWord = "type argument";

    /// <summary>How an instantiation is named, `Option&lt;Int&gt;` or `ManyOption&lt;u8, Bool&gt;`.</summary>
    private const string ArgumentsOpen = "<";
    private const string ArgumentsClose = ">";
    private const string ArgumentSeparator = ", ";

    private readonly IReadOnlyDictionary<string, CkType> _declared;
    private readonly IReadOnlyDictionary<string, DataDecl> _generic;
    private readonly StdlibTypes _stdlib;
    private readonly IReadOnlyDictionary<string, CkType> _bound;
    private readonly HashSet<string> _expanding;
    private readonly List<CheckedData> _instances;
    private readonly HashSet<string> _instancing;

    public TypeResolver(IReadOnlyDictionary<string, CkType> declared, IReadOnlyDictionary<string, DataDecl> generic,
        StdlibTypes stdlib)
        : this(declared, generic, stdlib, new Dictionary<string, CkType>(StringComparer.Ordinal),
            new HashSet<string>(StringComparer.Ordinal), [], new HashSet<string>(StringComparer.Ordinal))
    {
    }

    private TypeResolver(IReadOnlyDictionary<string, CkType> declared, IReadOnlyDictionary<string, DataDecl> generic,
        StdlibTypes stdlib, IReadOnlyDictionary<string, CkType> bound, HashSet<string> expanding, List<CheckedData> instances,
        HashSet<string> instancing)
    {
        _declared = declared;
        _generic = generic;
        _stdlib = stdlib;
        _bound = bound;
        _expanding = expanding;
        _instances = instances;
        _instancing = instancing;
    }

    /// <summary>Every instantiation of a generic data type made so far, in the order they were first written.</summary>
    public IReadOnlyList<CheckedData> Instances => _instances;

    public CkType Resolve(TypeRef type)
    {
        if (type.Function is not null)
        {
            throw new DiagnosticException(type.File, type.Span,
                $"`{type.File.Slice(type.Span)}` is the type of a lambda, which is passed straight into a call and never stored",
                "Only a function's parameter has a type `Fn(…) -> …`; pass the lambda to it, as in `count(n => n > 2, xs)`.");
        }

        var name = type.Name.Text;
        var arguments = type.Arguments?.Arguments ?? [];
        if (arguments.Count == 0 && (_bound.GetValueOrDefault(name) ?? NamedOrAlias(name)) is { } named)
        {
            return named;
        }

        if (_generic.TryGetValue(name, out var data))
        {
            return Instance(data, Arguments(type, data, arguments));
        }

        if (name == ListType.StringName && _stdlib.Newtype(name) is not null)
        {
            return ResolveString(type, arguments);
        }

        return name == ListType.ListName && _stdlib.Newtype(name) is not null ? ResolveList(type, arguments) : throw Unknown(type);
    }

    /// <summary>
    /// The type, or null when it names a float leaf, which this compiler does not load. Any other type that does not
    /// resolve is an error, reported where it is written.
    /// </summary>
    public CkType? ResolveIfLoaded(TypeRef type) => _stdlib.Unloaded(type.Name.Text) ? null : Resolve(type);

    /// <summary>A type a `let` or a record field stores, which must carry every list's capacity.</summary>
    public CkType ResolveStored(TypeRef type)
    {
        var resolved = Resolve(type);
        return !SizedTypes.Includes(resolved)
            ? throw new DiagnosticException(type.File, type.Span,
                $"`{resolved}` has no capacity, so it cannot be stored",
                "Write the most elements it may hold, as in `List<Int, 8>`.")
            : resolved;
    }

    /// <summary>
    /// The type of a function's parameter: one a `let` may store, or `Fn(Int) -&gt; Bool`, whose parameter and result
    /// types each are.
    /// </summary>
    public CkType ResolveParameter(TypeRef type) =>
        type.Function is { } function
            ? new FnType([.. function.Parameters.Select(parameter => ResolveStored(parameter.Type!))], ResolveStored(function.Result))
            : ResolveStored(type);

    /// <summary>Whether a type of this name is declared, a record or data type of the program or a type of the stdlib.</summary>
    public bool Declares(string name) => _declared.ContainsKey(name) || _generic.ContainsKey(name) || _stdlib.Declares(name);

    /// <summary>The generic data type of this name, as `Option`, or null.</summary>
    public DataDecl? Generic(string name) => _generic.GetValueOrDefault(name);

    /// <summary>
    /// <paramref name="data"/> at <paramref name="arguments"/>, one per type parameter, as `Option&lt;Int&gt;`: a data type
    /// whose variants are made once, the first time it is named. A data type met again while its variants are made
    /// holds itself, which layout refuses.
    /// </summary>
    public DataType Instance(DataDecl data, IReadOnlyList<CkType> arguments)
    {
        var type = new DataType($"{data.Name.Text}{ArgumentsOpen}{string.Join(ArgumentSeparator, arguments)}{ArgumentsClose}");
        if (_instances.Exists(instance => instance.Type == type) || !_instancing.Add(type.Name))
        {
            return type;
        }

        var bound = data.Generics!.Parameters.Zip(arguments)
            .ToDictionary(pair => pair.First.Name.Text, pair => pair.Second, StringComparer.Ordinal);
        _instances.Add(RecordDeclarations.Resolve(data, type, Bound(bound)));
        _instancing.Remove(type.Name);
        return type;
    }

    /// <summary>
    /// This resolver for the fields of <paramref name="variant"/>: they name the type parameters it lists, which its
    /// declaration checked are its data type's.
    /// </summary>
    public TypeResolver For(RecordDecl variant) =>
        Bound((variant.Generics?.Parameters ?? []).ToDictionary(parameter => parameter.Name.Text,
            parameter => _bound[parameter.Name.Text], StringComparer.Ordinal));

    private TypeResolver Bound(IReadOnlyDictionary<string, CkType> bound) =>
        new(_declared, _generic, _stdlib, bound, _expanding, _instances, _instancing);

    /// <summary>The type arguments of a generic data type: one stored type per type parameter.</summary>
    private List<CkType> Arguments(TypeRef type, DataDecl data, IReadOnlyList<TypeArgument> arguments)
    {
        var parameters = data.Generics!.Parameters;
        if (parameters.FirstOrDefault(parameter => parameter.Type is not null) is { } value)
        {
            throw new DiagnosticException(value.File, value.Span,
                $"`{data.Name.Text}` declares the value parameter `{value.Name.Text}`, which is not delivered yet",
                "Declare type parameters alone, as in `data Option<T>`.");
        }

        if (arguments.Count != parameters.Count)
        {
            throw new DiagnosticException(type.File, type.Span,
                $"`{data.Name.Text}` takes {Plural.Of(parameters.Count, TypeArgumentWord)}, found {arguments.Count}",
                $"Write one type per type parameter, as in `{data.Name.Text}<{string.Join(ArgumentSeparator, parameters.Select(parameter => parameter.Name.Text))}>`.",
                code: ErrorCodes.TypeArity);
        }

        return [.. arguments.Select(argument => argument.Type is { } written ? ResolveStored(written)
            : throw new DiagnosticException(argument.File, argument.Span, $"`{data.Name.Text}` takes a type here, not a size",
                "Write a type, as in `Option<Int>`."))];
    }

    /// <summary>A type the stdlib must declare by name, such as `Int`, the type an integer literal takes.</summary>
    public CkType Required(string name, SourceFile where) =>
        NamedOrAlias(name) ?? throw new DiagnosticException(where.File, where.Module.Name.Span,
            $"no stdlib unit declares the type `{name}`", $"Declare `{name}` in Floor.ckh or Types.ck.",
            code: ErrorCodes.UnknownType);

    /// <summary>A declared record or data type or a Floor leaf by its name, else the alias of that name expanded, else null.</summary>
    private CkType? NamedOrAlias(string name) =>
        _declared.GetValueOrDefault(name) ?? _stdlib.Leaf(name) ?? (_stdlib.Alias(name) is { } alias ? Expand(alias) : null);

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
            return target.Accept(new Aliased(alias.Name.Text));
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
        _stdlib.Leaf(ListType.TextElement) ?? throw new DiagnosticException(type.File, type.Span,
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

    /// <summary>
    /// An alias's target under the alias's name: an integer or a list prints the name it was written as, and a type of
    /// any other kind keeps its own.
    /// </summary>
    private sealed class Aliased(string name) : ICkTypeVisitor<CkType>
    {
        public CkType VisitInteger(IntegerType integer) => integer with { Name = name };

        public CkType VisitBool(BoolType truth) => truth;

        public CkType VisitList(ListType list) => list with { Name = name };

        public CkType VisitRecord(RecordType record) => record;

        public CkType VisitData(DataType data) => data;

        public CkType VisitFn(FnType fn) => fn;
    }
}
