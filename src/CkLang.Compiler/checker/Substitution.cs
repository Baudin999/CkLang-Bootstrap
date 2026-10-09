using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// A type with each type parameter in it replaced by the type <paramref name="types"/> holds for it, one per type
/// parameter of its function. A type parameter whose function it does not hold, or which is not pinned yet, stays
/// itself. A type that holds no type parameter is answered as it is. An instance of a generic data type at a type
/// parameter, `Option&lt;T&gt;`, becomes the instance at its replaced arguments, `Option&lt;i64&gt;`, which
/// <see cref="RecordSet.Find(DataType)"/> makes the first time it is named. The element of a type parameter guarded by
/// the bare `List` is the element of the type that one is replaced by.
/// </summary>
public sealed class Substitution(IReadOnlyDictionary<Item, IReadOnlyList<CkType?>> types) : ICkTypeVisitor<CkType>
{
    /// <summary><paramref name="type"/>, written in <paramref name="function"/>, at the type arguments of one call to it.</summary>
    public static CkType Of(CkType type, Item function, IReadOnlyList<CkType?> arguments) =>
        arguments.Count == 0 ? type : type.Accept(new Substitution(new Dictionary<Item, IReadOnlyList<CkType?>> { [function] = arguments }));

    private readonly IReadOnlyDictionary<Item, IReadOnlyList<CkType?>> _types = types;

    /// <summary><paramref name="outer"/>, or no substitution, that also replaces <paramref name="parameter"/> by <paramref name="member"/>.</summary>
    public static Substitution With(Substitution? outer, TypeParameter parameter, CkType member)
    {
        var types = outer is null ? new Dictionary<Item, IReadOnlyList<CkType?>>(ReferenceEqualityComparer.Instance)
            : new Dictionary<Item, IReadOnlyList<CkType?>>(outer._types, ReferenceEqualityComparer.Instance);
        CkType?[] arguments = types.TryGetValue(parameter.Owner, out var held) ? [.. held] : new CkType?[parameter.Arity];
        arguments[parameter.Index] = member;
        types[parameter.Owner] = arguments;
        return new Substitution(types);
    }

    /// <summary>
    /// The type parameter a call pins through a parameter of <paramref name="declared"/>, or null: the first of
    /// <see cref="Reaching"/> outside a function type. A function value is typed by the parameter it is passed to,
    /// never by itself, so a call pins no type parameter through `Fn(T) -&gt; T`; another parameter pins it.
    /// </summary>
    public static TypeParameter? Reached(CkType declared)
    {
        var shape = declared.Accept(Shapes.Instance);
        if (shape.Parameter is not null || !shape.Typed)
        {
            return shape.Parameter;
        }

        foreach (var part in shape.Parts)
        {
            if (Reached(part) is { } reached)
            {
                return reached;
            }
        }

        return null;
    }

    /// <summary>
    /// Each type parameter <paramref name="type"/> holds, in the order <see cref="Pin"/> reaches them: `T` itself, the
    /// element of `List&lt;T, N&gt;`, each type argument of `Option&lt;T&gt;` and of the data type of a variant, and each
    /// parameter and the result of `Fn(T) -&gt; U`. A type it reaches none in holds none.
    /// </summary>
    public static IEnumerable<TypeParameter> Reaching(CkType type)
    {
        var shape = type.Accept(Shapes.Instance);
        return shape.Parameter is { } parameter ? [parameter] : shape.Parts.SelectMany(Reaching);
    }

    /// <summary>Whether <paramref name="type"/> holds a type parameter anywhere.</summary>
    public static bool Holds(CkType type) => Reaching(type).Any();

    /// <summary>
    /// Pins each type parameter <paramref name="declared"/> reaches, unless it is pinned already, to the part of
    /// <paramref name="actual"/> at its place: `T` to the whole, the element of `List&lt;T, N&gt;` to the element of a
    /// list of any capacity, and each part of any other type to the part of a type of the same kind.
    /// </summary>
    public static void Pin(CkType declared, CkType actual, CkType?[] pinned)
    {
        var shape = declared.Accept(Shapes.Instance);
        if (shape.Parameter is { } parameter)
        {
            pinned[parameter.Index] ??= actual;
            return;
        }

        var given = actual.Accept(Shapes.Instance);
        if (Equals(shape.Kind, given.Kind) && shape.Parts.Count == given.Parts.Count)
        {
            foreach (var (part, at) in shape.Parts.Zip(given.Parts))
            {
                Pin(part, at, pinned);
            }
        }
    }

    /// <summary>
    /// Whether <paramref name="general"/> becomes <paramref name="type"/> once each type parameter it reaches is pinned
    /// from <paramref name="type"/> by <see cref="Pin"/>: `Option&lt;T&gt;` covers every `Option&lt;…&gt;`, and a type that holds
    /// no type parameter covers itself alone.
    /// </summary>
    public static bool Covers(CkType general, CkType type) =>
        Reaching(general).FirstOrDefault() is not { } parameter ? general == type : Of(general, parameter.Owner, Pinned(parameter.Arity, general, type)) == type;

    /// <summary>
    /// The type each of the <paramref name="arity"/> type parameters of a function is pinned to where
    /// <paramref name="declared"/>, written in it, takes <paramref name="actual"/>, or null for one it does not reach.
    /// </summary>
    public static CkType?[] Pinned(int arity, CkType declared, CkType actual)
    {
        var pinned = new CkType?[arity];
        Pin(declared, actual, pinned);
        return pinned;
    }

    public CkType VisitInteger(IntegerType integer) => integer;

    public CkType VisitBool(BoolType truth) => truth;

    public CkType VisitList(ListType list)
    {
        var element = list.Element.Accept(this);
        return element == list.Element ? list : list with { Element = element };
    }

    /// <summary>A variant of `Option&lt;T&gt;` is the variant of the same name of the instance its data type becomes.</summary>
    public CkType VisitRecord(RecordType record) =>
        record.Union is { } union && Holds(union) ? RecordType.Of((DataType)VisitData(union), record.Variant!) : record;

    public CkType VisitData(DataType data) =>
        !Holds(data) ? data : data with { Arguments = [.. data.Arguments.Select(argument => argument.Accept(this))] };

    public CkType VisitFn(FnType fn) => new FnType([.. fn.Parameters.Select(parameter => parameter.Accept(this))], fn.Result.Accept(this));

    public CkType VisitParameter(TypeParameter parameter) =>
        _types.GetValueOrDefault(parameter.Owner)?[parameter.Index] is not { } type ? parameter
        : parameter.IsElement ? ListType.ElementOf(type) ?? parameter
        : type;

    /// <summary>
    /// What a type is made of: the type parameter it is, or its kind, a list's capacity, and its parts, each of which
    /// may hold a type parameter, and whether a value of it is typed by itself, so a call pins through its parts.
    /// </summary>
    private sealed record Shape(TypeParameter? Parameter, object? Kind, int? Measure, IReadOnlyList<CkType> Parts, bool Typed = true);

    /// <summary>The <see cref="Shape"/> of each kind of type.</summary>
    private sealed class Shapes : ICkTypeVisitor<Shape>
    {
        public static readonly Shapes Instance = new();

        public Shape VisitInteger(IntegerType integer) => new(null, integer, null, []);

        public Shape VisitBool(BoolType truth) => new(null, truth, null, []);

        public Shape VisitList(ListType list) => new(null, ListType.ListName, list.Capacity, [list.Element]);

        /// <summary>A variant is its data type's, at the same arguments; a record holds no type parameter.</summary>
        public Shape VisitRecord(RecordType record) =>
            record.Union is { } union ? new(null, (union.Declared, record.Variant), null, union.Arguments) : new(null, record, null, []);

        public Shape VisitData(DataType data) => new(null, data.Declared, null, data.Arguments);

        /// <summary>A function value is typed by the parameter it is passed to, never by itself.</summary>
        public Shape VisitFn(FnType fn) => new(null, (nameof(FnType), fn.Parameters.Count), null, [.. fn.Parameters, fn.Result], Typed: false);

        public Shape VisitParameter(TypeParameter parameter) => new(parameter, null, null, []);
    }
}
